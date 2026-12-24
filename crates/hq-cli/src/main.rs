//! Command line front end that renders audio offline, so the whole processing
//! chain can be tested on machines without speakers. Single threaded.

use std::path::PathBuf;
use std::process::ExitCode;

use hq_audio::render::{RenderOptions, render};
use hq_core::{EqPreset, EqualizerSettings};

const USAGE: &str = "usage: hq-cli render <input> <output.wav> [--rate HZ] [--preset NAME]";

fn main() -> ExitCode {
    match run(std::env::args().skip(1)) {
        Ok(message) => {
            println!("{message}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("hq-cli: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run(mut args: impl Iterator<Item = String>) -> Result<String, String> {
    if args.next().as_deref() != Some("render") {
        return Err(USAGE.into());
    }
    let mut paths = Vec::new();
    let mut options = RenderOptions::default();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--rate" => {
                let rate = args.next().and_then(|value| value.parse().ok());
                options.sample_rate = Some(rate.ok_or("--rate needs a number in hertz")?);
            }
            "--preset" => {
                let name = args.next().ok_or("--preset needs a name")?;
                options.equalizer = Some(preset(&name)?);
            }
            _ => paths.push(PathBuf::from(arg)),
        }
    }
    let [input, output] = paths.as_slice() else {
        return Err(USAGE.into());
    };
    let frames = render(input, output, &options).map_err(|error| error.to_string())?;
    Ok(format!("wrote {frames} frames to {}", output.display()))
}

fn preset(name: &str) -> Result<EqualizerSettings, String> {
    let presets = EqPreset::builtin();
    let found = presets.iter().find(|p| p.name.eq_ignore_ascii_case(name));
    let preset = found.ok_or_else(|| {
        let names: Vec<_> = presets.iter().map(|p| p.name.as_str()).collect();
        format!("unknown preset {name}; choose one of {}", names.join(", "))
    })?;
    Ok(EqualizerSettings {
        bands: preset.bands,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(args: &[&str]) -> Result<String, String> {
        run(args.iter().map(|a| (*a).to_owned()))
    }

    #[test]
    fn bad_arguments_are_reported() {
        assert!(call(&[]).is_err());
        assert!(call(&["render", "only-one"]).is_err());
        assert!(call(&["render", "a", "b", "--rate", "x"]).is_err());
        assert!(call(&["render", "a", "b", "--preset", "nope"]).is_err());
        assert!(call(&["render", "/does/not/exist", "out.wav"]).is_err());
    }
}
