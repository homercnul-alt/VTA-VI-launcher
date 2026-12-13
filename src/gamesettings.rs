//! "Graphismes réduits": the title's own advanced graphics settings (RAGE's
//! `rage__fwSystemSettingsCollection`, `storage\settings\settings.xml` in its data folder)
//! lowered before a start, the way a last-generation console build trades detail for frame
//! rate; the player's file kept beside it (`settings.xml.vta-original`) and put back when the
//! box is cleared. Fewer and simpler objects drawn is fewer draws and copies for the layer,
//! whose CPU side sets the frame rate on a 6-core CPU.

use std::path::{Path, PathBuf};

/// The values written, by element name: `(name, value)`. Their meaning is read from the names
/// RAGE gives them and the values the title wrote, not from documentation:
/// - `lodScale` 1.0 -> 0.7, `grassLod` 0.8 -> 0.4: shorter detail distances, less grass;
/// - `decorationResolutionShift` 1 -> 2: decorations at a quarter of the size instead of half;
/// - `motionBlur`, `shadowParticleShadows`, `waterReflectionSSR`: off;
/// - `waterReflectionResX/Y` 512x256 -> 256x128, `ssroSampleCount` 2 -> 1,
///   `lensFlaresScreenResDivExponent` 2 -> 3;
/// - `manualMipBias` -1.5 -> 0: textures sampled at their natural level instead of a sharper one.
pub const LOW: [(&str, &str); 11] = [
    ("lodScale", "0.700000"),
    ("grassLod", "0.400000"),
    ("decorationResolutionShift", "2"),
    ("motionBlur", "false"),
    ("shadowParticleShadows", "false"),
    ("waterReflectionSSR", "false"),
    ("waterReflectionResX", "256"),
    ("waterReflectionResY", "128"),
    ("ssroSampleCount", "1"),
    ("lensFlaresScreenResDivExponent", "3"),
    ("manualMipBias", "0.000000"),
];

/// `xml` with each `<name value="..." />` of `values` set; elements it lacks are left out.
pub fn with_values(xml: &str, values: &[(&str, &str)]) -> String {
    let mut out = xml.to_owned();
    for (name, value) in values {
        let open = format!("<{name} value=\"");
        let Some(at) = out.find(&open) else { continue };
        let from = at + open.len();
        let Some(len) = out[from..].find('"') else { continue };
        out.replace_range(from..from + len, value);
    }
    out
}

pub fn settings_file(title_data: &Path) -> PathBuf {
    title_data.join("storage").join("settings").join("settings.xml")
}

fn original_of(file: &Path) -> PathBuf {
    file.with_extension("xml.vta-original")
}

/// Before a start: with `low`, the player's file kept once and the lowered one written;
/// without, the kept one put back. Nothing if the title has written no settings yet.
pub fn apply(title_data: &Path, low: bool) -> std::io::Result<()> {
    let file = settings_file(title_data);
    let original = original_of(&file);
    if low {
        let Ok(xml) = std::fs::read_to_string(&file) else { return Ok(()) };
        if !original.exists() {
            std::fs::write(&original, &xml)?;
        }
        let source = std::fs::read_to_string(&original)?;
        std::fs::write(&file, with_values(&source, &LOW))
    } else if original.exists() {
        // The title may have saved other choices since (brightness, language): those are kept,
        // only the lowered values go back to the player's.
        let kept = std::fs::read_to_string(&original)?;
        let now = std::fs::read_to_string(&file).unwrap_or_else(|_| kept.clone());
        let theirs: Vec<(String, String)> = LOW
            .iter()
            .filter_map(|(name, _)| value_of(&kept, name).map(|v| ((*name).to_owned(), v)))
            .collect();
        let back: Vec<(&str, &str)> = theirs.iter().map(|(n, v)| (n.as_str(), v.as_str())).collect();
        std::fs::write(&file, with_values(&now, &back))?;
        std::fs::remove_file(&original)
    } else {
        Ok(())
    }
}

fn value_of(xml: &str, name: &str) -> Option<String> {
    let open = format!("<{name} value=\"");
    let from = xml.find(&open)? + open.len();
    let len = xml[from..].find('"')?;
    Some(xml[from..from + len].to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    const XML: &str = "<a>\n  <lodScale value=\"1.000000\" />\n  <motionBlur value=\"true\" />\n  <gamma value=\"15\" />\n</a>\n";

    #[test]
    fn lowers_only_the_named_values() {
        let low = with_values(XML, &LOW);
        assert!(low.contains("<lodScale value=\"0.700000\" />"));
        assert!(low.contains("<motionBlur value=\"false\" />"));
        assert!(low.contains("<gamma value=\"15\" />"));
        assert_eq!(low.lines().count(), XML.lines().count());
    }

    #[test]
    fn apply_and_put_back() {
        let dir = std::env::temp_dir().join(format!("vta-vi-gs-{}", std::process::id()));
        let file = settings_file(&dir);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, XML).unwrap();
        apply(&dir, true).unwrap();
        assert!(std::fs::read_to_string(&file).unwrap().contains("0.700000"));
        // Twice: the kept original stays the player's.
        apply(&dir, true).unwrap();
        assert_eq!(std::fs::read_to_string(original_of(&file)).unwrap(), XML);
        // The title changed gamma meanwhile: kept; the lowered values go back.
        let changed = std::fs::read_to_string(&file).unwrap().replace("value=\"15\"", "value=\"20\"");
        std::fs::write(&file, changed).unwrap();
        apply(&dir, false).unwrap();
        let back = std::fs::read_to_string(&file).unwrap();
        assert!(back.contains("<lodScale value=\"1.000000\" />") && back.contains("<motionBlur value=\"true\" />"));
        assert!(back.contains("<gamma value=\"20\" />"));
        assert!(!original_of(&file).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
