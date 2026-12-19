use std::process::{Command, Stdio};

// Detached on purpose: the opener forks a browser and must not inherit
// the terminal. A child holding stdout open would wedge whatever shell
// launched Kawi after the editor exits.
pub(super) fn open_url(url: &str) -> std::io::Result<()> {
    let (program, args) = opener_command(url);
    Command::new(program)
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
}

fn opener_command(url: &str) -> (&'static str, Vec<&str>) {
    #[cfg(target_os = "macos")]
    {
        ("open", vec![url])
    }
    #[cfg(not(target_os = "macos"))]
    {
        ("xdg-open", vec![url])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_url_is_the_only_argument() {
        let (program, args) = opener_command("https://example.com/F401");
        assert_eq!(args, ["https://example.com/F401"]);
        #[cfg(target_os = "macos")]
        assert_eq!(program, "open");
        #[cfg(not(target_os = "macos"))]
        assert_eq!(program, "xdg-open");
    }
}
