//! Access to the settings of XFCE, through `xfconf-query`.

use std::path::Path;
use std::process::Command;

/// Runs a program with untranslated output and dots in decimal numbers.
fn run(program: &str, arguments: &[&str]) -> Result<String, String> {
    let output = Command::new(program)
        .env("LC_ALL", "C")
        .args(arguments)
        .output()
        .map_err(|error| format!("{program}: {error}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    } else {
        let error = String::from_utf8_lossy(&output.stderr);
        Err(format!("{program}: {}", error.trim()))
    }
}

/// A channel and a property.
pub type Setting<'a> = (&'a str, &'a str);

pub fn get((channel, property): Setting) -> Option<String> {
    run("xfconf-query", &["-c", channel, "-p", property]).ok()
}

/// Sets a property, creating it if needed.
pub fn set((channel, property): Setting, kind: &str, values: &[&str]) -> Result<(), String> {
    let mut arguments = vec!["-c", channel, "-p", property, "-n"];
    if values.len() > 1 {
        arguments.push("-a");
    }
    add(arguments, kind, values)
}

/// Sets a property that is a list, even of a single value.
pub fn set_list((channel, property): Setting, kind: &str, values: &[&str]) -> Result<(), String> {
    add(
        vec!["-c", channel, "-p", property, "-n", "-a"],
        kind,
        values,
    )
}

fn add<'a>(mut arguments: Vec<&'a str>, kind: &'a str, values: &[&'a str]) -> Result<(), String> {
    for value in values {
        arguments.extend(["-t", kind, "-s", value]);
    }
    run("xfconf-query", &arguments).map(drop)
}

/// Goes back to the default value of the system, if any.
pub fn reset((channel, property): Setting) -> Result<(), String> {
    run("xfconf-query", &["-c", channel, "-p", property, "-r"]).map(drop)
}

/// Fails when settings cannot be accessed.
pub fn check() -> Result<(), String> {
    run("xfconf-query", &["-c", "xsettings", "-l"]).map(drop)
}

/// Runs a script written by `save_script`, up to its first error.
pub fn run_script(path: &Path) -> Result<(), String> {
    run("sh", &["-e", &path.to_string_lossy()]).map(drop)
}

/// Names of the connected monitors.
pub fn monitors() -> Vec<String> {
    parse_monitors(&run("xrandr", &["--query"]).unwrap_or_default())
}

fn parse_monitors(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| {
            let (name, rest) = line.split_once(" connected ")?;
            // "primary 1920x1080+0+0 (normal ...": absent when turned off.
            let on = rest.split_whitespace().any(|word| word.contains('+'));
            on.then(|| name.to_owned())
        })
        .collect()
}

/// Folders of `/backdrop/screen0/monitorX/workspaceN` that hold a wallpaper:
/// those that exist already, and one per connected monitor.
pub fn backdrops(monitors: &[String]) -> Vec<String> {
    let list = run("xfconf-query", &["-c", "xfce4-desktop", "-l"]).unwrap_or_default();
    let mut backdrops: Vec<String> = list
        .lines()
        .filter(|line| line.starts_with("/backdrop/") && line.contains("/workspace"))
        .filter_map(|line| Some(line.rsplit_once('/')?.0.to_owned()))
        .chain(
            monitors
                .iter()
                .map(|name| format!("/backdrop/screen0/monitor{name}/workspace0")),
        )
        .collect();
    backdrops.sort();
    backdrops.dedup();
    backdrops
}

/// Argument of a shell command.
pub fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// Writes a script that puts back the current values of `settings`. Those it
/// already has are kept: only the state before the first change matters.
/// `commands` are run as well.
pub fn save_script(
    path: &Path,
    settings: &[(&str, String, &str)],
    commands: &[String],
) -> std::io::Result<()> {
    let mut script = match std::fs::read_to_string(path) {
        Ok(script) => script,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            "#!/bin/sh\n# Settings of XFCE before xfce-plus changed them.\nexport LC_ALL=C\n"
                .to_owned()
        }
        Err(error) => return Err(error),
    };
    for (channel, property, kind) in settings {
        let place = format!("xfconf-query -c {channel} -p {}", quote(property));
        if script.contains(&format!("{place} ")) {
            continue;
        }
        script += &match get((channel, property)) {
            None => format!("{place} -r\n"),
            // "Value is an array with 4 items:", an empty line, then items.
            Some(value) if value.starts_with("Value is an array") => {
                let items: String = value
                    .lines()
                    .skip(2)
                    .map(|item| format!(" -t {kind} -s {}", quote(item)))
                    .collect();
                format!("{place} -n -a{items}\n")
            }
            Some(value) => format!("{place} -n -t {kind} -s {}\n", quote(&value)),
        };
    }
    for command in commands {
        if !script.contains(command) {
            script += &format!("{command}\n");
        }
    }
    std::fs::write(path, script)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monitors_that_are_off_are_ignored() {
        let text = "Screen 0: minimum 320 x 200\n\
                    eDP-1 connected (normal left inverted right x axis y axis)\n\
                    DP-1-3 connected primary 1920x1080+0+0 (normal left) 476mm x 268mm\n   \
                    1920x1080     60.00*+  50.00\n\
                    HDMI-1 disconnected (normal left)\n";
        assert_eq!(parse_monitors(text), ["DP-1-3"]);
    }
}
