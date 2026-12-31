//! « Serveurs AmericasM »: the public servers of AmericasM (<https://americasm.tech>), a multiplayer
//! program of its own. Their list is read only while its window is open; joining one opens
//! `americasm://connect/<id>` in the installed AmericasM, which starts the game with its own
//! emulator and settings. The launcher neither brings nor downloads it.
//!
//! What a server says of itself is written by whoever runs it: it is shortened, cleaned and shown
//! as plain text, and only an id of the exact shape goes into the link.

use std::path::PathBuf;
use std::time::{Duration, Instant};
use windows_sys::Win32::Networking::WinHttp::*;
use windows_sys::Win32::System::Registry::HKEY_CLASSES_ROOT;

/// AmericasM's site, where it is downloaded.
pub const DOWNLOAD_PAGE: &str = "https://americasm.tech";
const HOST: &str = "americasm.tech";
const LIST: &str = "/v1/directory";
/// A longer answer is not the list.
const LIST_MOST: usize = 4 << 20;
const SERVERS_MOST: usize = 500;
/// How long reading the list may take in all.
const FETCH_MOST: Duration = Duration::from_secs(20);

#[derive(Debug, PartialEq, Clone)]
pub struct Server {
    pub id: String,
    pub name: String,
    pub about: String,
    pub tags: Vec<String>,
    pub players: u32,
    pub places: u32,
    /// Only the players its owner let in may join.
    pub whitelist: bool,
}

/// Why there is no list.
#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Trouble {
    Offline,
    /// The site answered something that is not the list.
    Answer,
}

impl Server {
    pub fn full(&self) -> bool {
        self.places > 0 && self.players >= self.places
    }

    /// Its line in the list: the counts as wide as each other (U+2007 is a blank digit).
    pub fn line(&self) -> String {
        let count = format!("{:\u{2007}>4} / {:\u{2007}<4}", self.players, self.places);
        let marks = [(self.whitelist, "Whitelist"), (self.full(), "Complet")];
        let marks: String = marks.iter().filter(|(on, _)| *on).map(|(_, m)| format!("   [{m}]")).collect();
        format!("{count}   {}{marks}", self.name)
    }

    /// Whether every word of the search is in its name, tags or description.
    pub fn matches(&self, search: &str) -> bool {
        let text = format!("{} {} {}", self.name, self.tags.join(" "), self.about).to_lowercase();
        search.to_lowercase().split_whitespace().all(|word| text.contains(word))
    }
}

/// `cta:` and 32 lowercase hexadecimal digits.
fn is_id(id: &str) -> bool {
    id.strip_prefix("cta:").is_some_and(|hex| hex.len() == 32 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
}

/// The link that opens AmericasM on a server; `None` for an id of another shape.
pub fn link(id: &str) -> Option<String> {
    is_id(id).then(|| format!("americasm://connect/{id}"))
}

/// One line without control characters nor those that turn the direction of the text, of `most` letters.
fn clean(text: &str, most: usize) -> String {
    let plain: String = text
        .chars()
        .map(|c| if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') { ' ' } else { c })
        .filter(|c| !matches!(c, '\u{61c}' | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}'))
        .collect();
    let line = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= most {
        return line;
    }
    let cut: String = line.chars().take(most).collect();
    format!("{}…", cut.trim_end())
}

/// The list as the window shows it, those with more players first. A server that is not well formed
/// is left out; `None` when the answer is no list at all.
fn read(answer: &[u8]) -> Option<Vec<Server>> {
    let Json::List(all) = Json::read(std::str::from_utf8(answer).ok()?)? else { return None };
    let mut seen = std::collections::HashSet::new();
    let mut servers = Vec::new();
    for s in &all {
        let text = |key| s.get(key).and_then(Json::text);
        let count = |key| s.get(key).map_or(0, Json::count);
        let Some(id) = text("server_id").filter(|id| is_id(id)) else { continue };
        let name = clean(text("name").unwrap_or_default(), 60);
        if name.is_empty() || !seen.insert(id) {
            continue;
        }
        let tags = match s.get("tags") {
            Some(Json::List(tags)) => {
                tags.iter().filter_map(Json::text).map(|t| clean(t, 24)).filter(|t| !t.is_empty()).take(6).collect()
            }
            _ => Vec::new(),
        };
        servers.push(Server {
            id: id.to_owned(),
            name,
            about: clean(text("description").unwrap_or_default(), 200),
            tags,
            players: count("players"),
            places: count("max_players"),
            whitelist: matches!(s.get("whitelisted"), Some(Json::Bool(true))),
        });
        if servers.len() == SERVERS_MOST {
            break;
        }
    }
    servers.sort_by_key(|s| std::cmp::Reverse(s.players));
    Some(servers)
}

// ---------------------------------------------------------------- the list, over WinHTTP

/// A WinHTTP handle, closed when let go.
struct Handle(*mut core::ffi::c_void);

impl Handle {
    fn new(h: *mut core::ffi::c_void) -> Result<Handle, Trouble> {
        if h.is_null() { Err(Trouble::Offline) } else { Ok(Handle(h)) }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: a handle WinHTTP gave, closed once.
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Asks AmericasM's site for its servers (it takes a while: not on the window's thread). Nothing
/// about the player or the PC is sent.
pub fn fetch() -> Result<Vec<Server>, Trouble> {
    let until = Instant::now() + FETCH_MOST;
    let agent = w(concat!("VTA-VI/", env!("CARGO_PKG_VERSION")));
    let (host, verb, path) = (w(HOST), w("GET"), w(LIST));
    let none = std::ptr::null();
    let sure = |ok: i32| if ok != 0 { Ok(()) } else { Err(Trouble::Offline) };
    let mut answer = Vec::new();
    // SAFETY: NUL-terminated strings and buffers of the length given, all alive through the calls;
    // the handles close after their last use, the request first.
    unsafe {
        let session = Handle::new(WinHttpOpen(agent.as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, none, none, 0))?;
        sure(WinHttpSetTimeouts(session.0, 10_000, 10_000, 10_000, 10_000))?;
        let site = Handle::new(WinHttpConnect(session.0, host.as_ptr(), INTERNET_DEFAULT_HTTPS_PORT, 0))?;
        let request = Handle::new(WinHttpOpenRequest(
            site.0,
            verb.as_ptr(),
            path.as_ptr(),
            none,
            none,
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        let stay = WINHTTP_OPTION_REDIRECT_POLICY_NEVER;
        sure(WinHttpSetOption(request.0, WINHTTP_OPTION_REDIRECT_POLICY, (&raw const stay).cast(), 4))?;
        sure(WinHttpSendRequest(request.0, none, 0, std::ptr::null(), 0, 0, 0))?;
        sure(WinHttpReceiveResponse(request.0, std::ptr::null_mut()))?;
        let (mut status, mut len) = (0u32, 4u32);
        sure(WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            none,
            (&raw mut status).cast(),
            &mut len,
            std::ptr::null_mut(),
        ))?;
        if status != 200 {
            return Err(Trouble::Answer);
        }
        let mut part = vec![0u8; 16 * 1024];
        loop {
            let mut got = 0u32;
            sure(WinHttpReadData(request.0, part.as_mut_ptr().cast(), part.len() as u32, &mut got))?;
            if got == 0 {
                break;
            }
            answer.extend_from_slice(&part[..got as usize]);
            if answer.len() > LIST_MOST {
                return Err(Trouble::Answer);
            }
            if Instant::now() > until {
                return Err(Trouble::Offline);
            }
        }
    }
    read(&answer).ok_or(Trouble::Answer)
}

// ---------------------------------------------------------------- the installed AmericasM

/// The program in the command Windows keeps for a kind of link: `"C:\...\AmericasM.exe" --connect-uri "%1"`.
fn program_of(command: &str) -> Option<PathBuf> {
    let command = command.trim();
    let program = match command.strip_prefix('"') {
        Some(rest) => rest.split_once('"')?.0,
        None => command.split_whitespace().next()?,
    };
    (!program.is_empty()).then(|| PathBuf::from(program))
}

/// AmericasM is here when Windows has a program for its links and that program is still in its place.
pub fn installed() -> bool {
    crate::online::read_string(HKEY_CLASSES_ROOT, r"americasm\shell\open\command", "")
        .as_deref()
        .and_then(program_of)
        .is_some_and(|p| p.is_file())
}

// ---------------------------------------------------------------- JSON

/// What the list needs of JSON, read whole or not at all.
#[derive(Debug, PartialEq)]
enum Json {
    Null,
    Bool(bool),
    Number(f64),
    Text(String),
    List(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    fn read(text: &str) -> Option<Json> {
        let mut reader = Reader { text, at: 0 };
        let value = reader.value(0)?;
        reader.blank();
        (reader.at == text.len()).then_some(value)
    }

    fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Object(all) => all.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    fn text(&self) -> Option<&str> {
        match self {
            Json::Text(t) => Some(t),
            _ => None,
        }
    }

    /// A number of players; 0 for what cannot be one.
    fn count(&self) -> u32 {
        match self {
            Json::Number(n) if (0.0..=100_000.0).contains(n) => *n as u32,
            _ => 0,
        }
    }
}

struct Reader<'a> {
    text: &'a str,
    at: usize,
}

impl Reader<'_> {
    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }

    fn blank(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\r' | b'\n')) {
            self.at += 1;
        }
    }

    /// Past `word`, or `None` where something else stands.
    fn eat(&mut self, word: &str) -> Option<()> {
        self.text.as_bytes()[self.at..].starts_with(word.as_bytes()).then(|| self.at += word.len())
    }

    fn value(&mut self, depth: u32) -> Option<Json> {
        if depth > 32 {
            return None;
        }
        self.blank();
        match self.peek()? {
            b'n' => self.eat("null").map(|()| Json::Null),
            b't' => self.eat("true").map(|()| Json::Bool(true)),
            b'f' => self.eat("false").map(|()| Json::Bool(false)),
            b'"' => self.string().map(Json::Text),
            b'[' => self.items("]", |r| r.value(depth + 1)).map(Json::List),
            b'{' => self
                .items("}", |r| {
                    r.blank();
                    let key = r.string()?;
                    r.blank();
                    r.eat(":")?;
                    Some((key, r.value(depth + 1)?))
                })
                .map(Json::Object),
            _ => {
                let from = self.at;
                while matches!(self.peek(), Some(b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E')) {
                    self.at += 1;
                }
                self.text[from..self.at].parse().ok().map(Json::Number)
            }
        }
    }

    /// What stands between the bracket here and `end`, separated by commas.
    fn items<T>(&mut self, end: &str, mut item: impl FnMut(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        self.at += 1;
        let mut out = Vec::new();
        self.blank();
        if self.eat(end).is_some() {
            return Some(out);
        }
        loop {
            out.push(item(self)?);
            self.blank();
            if self.eat(end).is_some() {
                return Some(out);
            }
            self.eat(",")?;
        }
    }

    fn string(&mut self) -> Option<String> {
        self.eat("\"")?;
        let mut out = String::new();
        loop {
            let rest = &self.text[self.at..];
            let stop = rest.find(['"', '\\'])?;
            out.push_str(&rest[..stop]);
            self.at += stop + 1;
            if rest.as_bytes()[stop] == b'"' {
                return Some(out);
            }
            let escape = self.peek()?;
            self.at += 1;
            out.push(match escape {
                b'"' | b'\\' | b'/' => escape as char,
                b'b' => '\u{8}',
                b'f' => '\u{c}',
                b'n' => '\n',
                b'r' => '\r',
                b't' => '\t',
                b'u' => {
                    let first = self.unit()?;
                    // The two halves of a character past U+FFFF; a half alone is no character.
                    if (0xD800..0xDC00).contains(&first) && self.eat("\\u").is_some() {
                        let second = self.unit()?;
                        char::decode_utf16([first, second]).next()?.unwrap_or('\u{FFFD}')
                    } else {
                        char::from_u32(first.into()).unwrap_or('\u{FFFD}')
                    }
                }
                _ => return None,
            });
        }
    }

    /// The four hexadecimal digits after `\u`.
    fn unit(&mut self) -> Option<u16> {
        let digits = self.text.get(self.at..self.at + 4).filter(|d| d.bytes().all(|b| b.is_ascii_hexdigit()))?;
        self.at += 4;
        u16::from_str_radix(digits, 16).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u32) -> String {
        format!("cta:{n:032x}")
    }

    #[test]
    fn the_list_is_read_with_the_fullest_first() {
        let list = format!(
            r#"[ {{"server_id":"{}","name":"Vide","players":0,"max_players":64,"tags":["rp"],"icon_url":null,"nested":{{"a":[1.5e1,-2,{{}}]}}}},
                 {{"server_id":"{}","name":"Plein \u00e9t\u00e9 \ud83c\udf34","description":"RP \"s\u00e9rieux\"\n/ fr","players":128,"max_players":128,
                   "tags":["rp",7,"","eu"],"whitelisted":true}} ]"#,
            id(1),
            id(2)
        );
        let servers = read(list.as_bytes()).unwrap();
        let busy = Server {
            id: id(2),
            name: "Plein été 🌴".into(),
            about: "RP \"sérieux\" / fr".into(),
            tags: vec!["rp".into(), "eu".into()],
            players: 128,
            places: 128,
            whitelist: true,
        };
        assert_eq!((&servers[0], servers[1].name.as_str(), servers.len()), (&busy, "Vide", 2));
        assert_eq!(busy.line(), "\u{2007}128 / 128\u{2007}   Plein été 🌴   [Whitelist]   [Complet]");
        assert_eq!(servers[1].line(), "\u{2007}\u{2007}\u{2007}0 / 64\u{2007}\u{2007}   Vide");
        assert!(busy.matches("") && busy.matches(" ÉTÉ eu ") && busy.matches("sérieux") && !busy.matches("été us"));
    }

    #[test]
    fn a_server_that_is_not_well_formed_does_not_spoil_the_others() {
        let list = format!(
            r#"[null,"text",{{}},{{"server_id":"cta:../../x","name":"Path"}},{{"server_id":"{}"}},{{"server_id":"{}","name":" \u202e\n"}},
                {{"server_id":"{}","name":"Kept","players":-4,"max_players":"64","tags":"rp","description":7,"whitelisted":"yes"}},
                {{"server_id":"{}","name":"Again"}}]"#,
            id(1),
            id(2),
            id(3),
            id(3)
        );
        let servers = read(list.as_bytes()).unwrap();
        assert_eq!(servers.len(), 1);
        let kept = &servers[0];
        assert!(kept.name == "Kept" && kept.players == 0 && kept.places == 0 && !kept.full());
        assert!(kept.tags.is_empty() && kept.about.is_empty() && !kept.whitelist);
        assert_eq!(read(b"[]"), Some(Vec::new()));
        let deep = "[".repeat(100_000);
        for answer in ["", "{\"error\":1}", "<html>", "[1,]", "[1", "[] []", "[\"\\u12\"]", "[\"\\ud83c", "[\"é\\", &deep] {
            assert!(read(answer.as_bytes()).is_none(), "{}", &answer[..answer.len().min(20)]);
        }
        assert!(read(b"[\"\xff\"]").is_none());
    }

    #[test]
    fn texts_are_one_short_plain_line() {
        assert_eq!(clean("a\u{0}b\r\n\t c\u{202e}d\u{200b}", 80), "a b cd");
        assert_eq!(clean("🌴🌴🌴🌴", 3), "🌴🌴🌴…");
        assert_eq!(clean("ab cd", 3), "ab…");
    }

    #[test]
    fn only_a_whole_id_goes_into_the_link() {
        assert_eq!(link(&id(10)), Some(format!("americasm://connect/{}", id(10))));
        for bad in ["".into(), "cta:1".into(), id(10).to_uppercase(), format!("{} ", id(1)), format!("{}&x=1", id(1)), format!("{}\" --x", id(1))] {
            assert_eq!(link(&bad), None, "{bad}");
        }
    }

    #[test]
    fn the_program_is_taken_from_the_command_of_windows() {
        assert_eq!(program_of(r#""C:\A b\AmericasM.exe" --connect-uri "%1""#), Some(PathBuf::from(r"C:\A b\AmericasM.exe")));
        assert_eq!(program_of(r"C:\AmericasM.exe %1"), Some(PathBuf::from(r"C:\AmericasM.exe")));
        for bad in ["", "  ", "\"", "\"\" %1"] {
            assert_eq!(program_of(bad), None, "{bad}");
        }
    }

    /// The real list, over the network: `cargo test --release -- --ignored reads_the_real_list --nocapture`.
    #[test]
    #[ignore]
    fn reads_the_real_list() {
        let servers = fetch().unwrap();
        println!("{} servers, AmericasM installed: {}", servers.len(), installed());
        assert!(servers.iter().all(|s| link(&s.id).is_some()));
    }
}
