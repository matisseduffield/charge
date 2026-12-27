//! Writes the sounds as files into the folder given, for listening to them on their own.
use charge::sounds::{Sound, wav};

fn main() {
    let folder = std::path::PathBuf::from(std::env::args().nth(1).expect("which folder?"));
    for (name, which) in [("low", Sound::Low), ("full", Sound::Full), ("switch", Sound::Switch)] {
        std::fs::write(folder.join(format!("{name}.wav")), wav(which)).unwrap();
    }
}
