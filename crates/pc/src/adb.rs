//! A cable without any network: Android's debug bridge carries the connection.

use anyhow::{Context, Result, bail};
use std::path::PathBuf;
use std::process::Command;

fn find() -> Option<PathBuf> {
    let exe = if cfg!(windows) { "adb.exe" } else { "adb" };
    let mut places: Vec<PathBuf> =
        std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    if let Ok(me) = std::env::current_exe() {
        places.extend(me.parent().map(|p| p.to_owned()));
    }
    for (var, below) in [
        ("ANDROID_HOME", "platform-tools"),
        ("ANDROID_SDK_ROOT", "platform-tools"),
        ("LOCALAPPDATA", "Android/Sdk/platform-tools"),
        ("HOME", "Android/Sdk/platform-tools"),
    ] {
        places.extend(std::env::var_os(var).map(|v| PathBuf::from(v).join(below)));
    }
    places.into_iter().map(|p| p.join(exe)).find(|p| p.is_file())
}

fn run(adb: &PathBuf, args: &[&str]) -> Result<String> {
    let mut c = Command::new(adb);
    c.args(args);
    #[cfg(windows)]
    {
        // No black window for a moment.
        std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
    }
    let o = c.output()?;
    if !o.status.success() {
        bail!("{}", String::from_utf8_lossy(&o.stderr).trim());
    }
    Ok(String::from_utf8_lossy(&o.stdout).into_owned())
}

/// The phones on a cable, as `serial state` lines say.
fn phones(list: &str) -> Vec<(&str, &str)> {
    list.lines().skip(1).filter_map(|l| l.split_once('\t')).map(|(s, t)| (s, t.trim())).collect()
}

/// An address on this computer that leads to the phone on the cable.
pub fn bridge() -> Result<String> {
    let adb = find().context(
        "adb was not found. Get Android's platform tools and put adb next to zrStream, \
         or turn on USB tethering on the phone, which needs no tools",
    )?;
    let list = run(&adb, &["devices"])?;
    let all = phones(&list);
    let Some((serial, _)) = all.iter().find(|p| p.1 == "device") else {
        bail!(match all.first() {
            Some((_, "unauthorized")) => "Unlock the phone and allow USB debugging",
            _ => "No phone on the cable. Turn on USB debugging in its developer options",
        });
    };
    let there = format!("tcp:{}", zrstream_core::wire::PORT);
    let port = run(&adb, &["-s", serial, "forward", "tcp:0", &there])?;
    Ok(format!("127.0.0.1:{}", port.trim()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn it_reads_the_list_of_phones() {
        let l = "List of devices attached\nR5CT\tdevice\nemulator-5554\tunauthorized\r\n\n";
        assert_eq!(super::phones(l), [("R5CT", "device"), ("emulator-5554", "unauthorized")]);
    }
}
