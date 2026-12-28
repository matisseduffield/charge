//! What was plugged in and what went wrong, written down when a device can't be found, so that it can be put right.

use hidapi::HidApi;
use std::path::{Path, PathBuf};

#[derive(Default)]
pub struct Seen {
    faults: Vec<String>,
}

impl Seen {
    pub fn failed(&mut self, what: String) {
        self.faults.push(what);
    }

    pub fn is_fine(&self) -> bool {
        self.faults.is_empty()
    }

    /// Only the two makers' devices: what else is plugged in is nobody's business.
    pub fn report(&self, api: &HidApi) -> String {
        let mut text = String::from("What went wrong:\r\n");
        for fault in &self.faults {
            text += &format!("  {fault}\r\n");
        }
        text += "\r\nLogitech and HyperX devices found (vendor, product, usage page, usage, name):\r\n";
        for d in api.device_list().filter(|d| [0x046D, 0x03F0, 0x0951].contains(&d.vendor_id())) {
            text += &format!("  {:04X} {:04X} {:04X} {:04X} {}\r\n", d.vendor_id(), d.product_id(), d.usage_page(), d.usage(), d.product_string().unwrap_or("?"));
        }
        text
    }

    pub fn write(&self, api: &HidApi, to: Option<PathBuf>) {
        if let Some(path) = to.filter(|_| !self.is_fine()) {
            note(&path, &self.report(api));
        }
    }
}

/// It's the same at every check for whoever has only one of the two, and is left alone then.
pub fn note(path: &Path, report: &str) {
    if !std::fs::read(path).is_ok_and(|now| now == report.as_bytes())
        && let Some(folder) = path.parent()
        && std::fs::create_dir_all(folder).is_ok()
    {
        let _ = std::fs::write(path, report);
    }
}
