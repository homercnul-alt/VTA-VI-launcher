//! Discord Rich Presence ("Joue à GTA VI" with the logo) through the desktop client's local
//! IPC pipe (`\\.\pipe\discord-ipc-N`): frames of op (u32 LE), length (u32 LE), JSON.
//!
//! What Discord shows comes from the user's own Discord application (Developer Portal): its
//! name is the game name ("Joue à <name>"), and its Rich Presence art asset named [`ASSET`]
//! is the picture. Its Application ID goes in `VTA VI.ini` as `discord=<id>`.

use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::process::Child;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The art asset key the logo must be uploaded under.
pub const ASSET: &str = "gta6";

const OP_HANDSHAKE: u32 = 0;
const OP_FRAME: u32 = 1;
const OP_CLOSE: u32 = 2;

/// The Application ID if it looks like one (a Discord snowflake: 17 to 20 digits).
pub fn client_id(s: &str) -> Option<&str> {
    let s = s.trim();
    ((17..=20).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit())).then_some(s)
}

fn frame(op: u32, json: &str) -> Vec<u8> {
    let mut b = Vec::with_capacity(8 + json.len());
    b.extend_from_slice(&op.to_le_bytes());
    b.extend_from_slice(&(json.len() as u32).to_le_bytes());
    b.extend_from_slice(json.as_bytes());
    b
}

fn quote(s: &str) -> String {
    let mut q = String::with_capacity(s.len() + 2);
    q.push('"');
    for c in s.chars() {
        match c {
            '"' => q.push_str("\\\""),
            '\\' => q.push_str("\\\\"),
            c if (c as u32) < 0x20 => q.push_str(&format!("\\u{:04x}", c as u32)),
            c => q.push(c),
        }
    }
    q.push('"');
    q
}

/// The SET_ACTIVITY command: Discord ties the activity to `pid` and drops it when that
/// process ends.
fn activity(pid: u32, start: u64, details: &str, nonce: u64) -> String {
    format!(
        r#"{{"cmd":"SET_ACTIVITY","args":{{"pid":{pid},"activity":{{"details":{},"timestamps":{{"start":{start}}},"assets":{{"large_image":{},"large_text":{}}}}}}},"nonce":"{nonce}"}}"#,
        quote(details),
        quote(ASSET),
        quote("Grand Theft Auto VI"),
    )
}

struct Pipe(File);

impl Pipe {
    fn open() -> Option<Pipe> {
        (0..10).find_map(|i| {
            OpenOptions::new()
                .read(true)
                .write(true)
                .open(format!(r"\\.\pipe\discord-ipc-{i}"))
                .ok()
                .map(Pipe)
        })
    }

    fn send(&mut self, op: u32, json: &str) -> std::io::Result<()> {
        self.0.write_all(&frame(op, json))
    }

    fn recv(&mut self) -> std::io::Result<(u32, String)> {
        let mut h = [0u8; 8];
        self.0.read_exact(&mut h)?;
        let op = u32::from_le_bytes([h[0], h[1], h[2], h[3]]);
        let len = u32::from_le_bytes([h[4], h[5], h[6], h[7]]) as usize;
        if len > 1 << 20 {
            return Err(std::io::Error::other("Discord frame too large"));
        }
        let mut body = vec![0u8; len];
        self.0.read_exact(&mut body)?;
        Ok((op, String::from_utf8_lossy(&body).into_owned()))
    }

    /// Handshake; `Err` with Discord's answer if it refuses the Application ID.
    fn hello(&mut self, id: &str) -> Result<(), String> {
        self.send(OP_HANDSHAKE, &format!(r#"{{"v":1,"client_id":{}}}"#, quote(id)))
            .map_err(|e| e.to_string())?;
        match self.recv().map_err(|e| e.to_string())? {
            (OP_FRAME, body) if body.contains("\"READY\"") => Ok(()),
            (op, body) => Err(format!("op {op}: {body}")),
        }
    }

    /// Sends the activity; `Err` with Discord's answer if it rejects it.
    fn set(&mut self, json: &str) -> Result<(), String> {
        self.send(OP_FRAME, json).map_err(|e| e.to_string())?;
        loop {
            match self.recv().map_err(|e| e.to_string())? {
                (OP_CLOSE, body) => return Err(body),
                (OP_FRAME, body) if body.contains("\"SET_ACTIVITY\"") => {
                    return if body.contains("\"ERROR\"") { Err(body) } else { Ok(()) };
                }
                // A PING (3) or an event of another command: not our answer.
                _ => continue,
            }
        }
    }
}

/// Keeps "Joue à …" on the user's Discord profile while `child` (the game) runs: connects
/// (again) whenever the Discord client is there, refreshes every minute, and lets the pipe
/// close when the game ends, which clears the activity. `log` gets one line per change.
pub fn while_running(id: &str, child: &mut Child, details: &str, log: impl Fn(&str)) {
    let pid = child.id();
    let start = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let mut pipe: Option<Pipe> = None;
    let mut next = Instant::now();
    let mut nonce = 0u64;
    let mut refused = false;
    loop {
        if !matches!(child.try_wait(), Ok(None)) {
            log("le jeu est fermé : statut Discord retiré");
            return;
        }
        if Instant::now() >= next && !refused {
            next = Instant::now() + Duration::from_secs(60);
            if pipe.is_none() {
                match Pipe::open() {
                    None => log("Discord n'est pas ouvert : nouvel essai dans 1 min"),
                    Some(mut p) => match p.hello(id) {
                        Ok(()) => pipe = Some(p),
                        Err(e) => {
                            // A wrong Application ID: asking again changes nothing.
                            refused = true;
                            log(&format!("Discord refuse l'Application ID {id} : {e}"));
                        }
                    },
                }
            }
            if let Some(p) = pipe.as_mut() {
                nonce += 1;
                match p.set(&activity(pid, start, details, nonce)) {
                    Ok(()) if nonce == 1 => log("statut Discord affiché"),
                    Ok(()) => {}
                    Err(e) => {
                        log(&format!("statut Discord refusé ou Discord fermé : {e}"));
                        pipe = None;
                        next = Instant::now() + Duration::from_secs(15);
                        nonce = 0;
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_are_op_length_body() {
        let f = frame(1, "{}");
        assert_eq!(f, [1, 0, 0, 0, 2, 0, 0, 0, b'{', b'}']);
    }

    #[test]
    fn application_ids_are_snowflakes() {
        assert_eq!(client_id(" 123456789012345678 "), Some("123456789012345678"));
        assert_eq!(client_id("12345"), None);
        assert_eq!(client_id("12345678901234567a"), None);
        assert_eq!(client_id(""), None);
    }

    #[test]
    fn activity_names_the_asset_and_escapes_text() {
        let a = activity(42, 1000, "En \"jeu\"\n", 7);
        assert!(a.contains(r#""pid":42"#));
        assert!(a.contains(r#""large_image":"gta6""#));
        assert!(a.contains(r#""details":"En \"jeu\"\u000a""#));
        assert!(a.contains(r#""start":1000"#));
        assert!(a.ends_with(r#""nonce":"7"}"#));
        // Balanced braces: valid nesting.
        assert_eq!(a.matches('{').count(), a.matches('}').count());
    }
}

/// Live check against the Discord client: `VTA_DISCORD_ID=<id> cargo test -- --ignored live`.
/// Shows the activity for 20 s, tied to a short-lived process standing in for the game.
#[cfg(test)]
#[test]
#[ignore]
fn live() {
    let id = std::env::var("VTA_DISCORD_ID").expect("VTA_DISCORD_ID");
    let mut child = std::process::Command::new("ping").args(["-n", "21", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
    let lines = std::sync::Mutex::new(Vec::new());
    while_running(client_id(&id).expect("an Application ID"), &mut child, "En jeu", |l| {
        eprintln!("discord: {l}");
        lines.lock().unwrap().push(l.to_owned());
    });
    assert!(lines.lock().unwrap().iter().any(|l| l == "statut Discord affiché"), "{:?}", lines.lock().unwrap());
}
