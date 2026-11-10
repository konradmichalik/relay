//! Terminal styling (concept §8.2.1, §6.4): colours only on a terminal, never with `NO_COLOR` (any
//! value) or `CI=true`; colour always repeats what a glyph or word already says.

use std::io::IsTerminal;

use clap::ValueEnum;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, ValueEnum)]
pub enum ColorChoice {
    /// Colours and source snippets on a terminal, plain otherwise.
    #[default]
    Auto,
    Always,
    Never,
}

const GREEN: &str = "\x1b[32m";
const RED: &str = "\x1b[31m";
const AMBER: &str = "\x1b[33m";
const DIM: &str = "\x1b[2m";
const RESET: &str = "\x1b[0m";

/// How output is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Style {
    pub color: bool,
    /// Diagnostics with a source snippet instead of one line.
    pub rich: bool,
}

impl Style {
    /// The style for stdout from the flag and the environment.
    pub fn detect(choice: ColorChoice) -> Self {
        let no_color = std::env::var_os("NO_COLOR").is_some();
        let ci = std::env::var("CI").is_ok_and(|value| value.eq_ignore_ascii_case("true"));
        decide(choice, std::io::stdout().is_terminal(), no_color, ci)
    }

    pub fn ok(self, text: &str) -> String {
        self.paint(GREEN, text)
    }

    pub fn risk(self, text: &str) -> String {
        self.paint(RED, text)
    }

    pub fn warn(self, text: &str) -> String {
        self.paint(AMBER, text)
    }

    pub fn dim(self, text: &str) -> String {
        self.paint(DIM, text)
    }

    fn paint(self, code: &str, text: &str) -> String {
        if self.color {
            format!("{code}{text}{RESET}")
        } else {
            text.to_owned()
        }
    }
}

/// `NO_COLOR` takes colours away but keeps snippets; `CI=true` and a pipe make everything plain.
pub fn decide(choice: ColorChoice, terminal: bool, no_color: bool, ci: bool) -> Style {
    match choice {
        ColorChoice::Always => Style {
            color: true,
            rich: true,
        },
        ColorChoice::Never => Style::default(),
        ColorChoice::Auto => {
            let rich = terminal && !ci;
            Style {
                color: rich && !no_color,
                rich,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAIN: Style = Style {
        color: false,
        rich: false,
    };

    #[test]
    fn auto_colours_only_an_undisturbed_terminal() {
        assert_eq!(
            decide(ColorChoice::Auto, true, false, false),
            Style {
                color: true,
                rich: true
            }
        );
        assert_eq!(decide(ColorChoice::Auto, false, false, false), PLAIN);
        assert_eq!(decide(ColorChoice::Auto, true, false, true), PLAIN);
        assert_eq!(
            decide(ColorChoice::Auto, true, true, false),
            Style {
                color: false,
                rich: true
            }
        );
    }

    #[test]
    fn the_flag_overrides_the_environment() {
        assert!(decide(ColorChoice::Always, false, true, true).color);
        assert_eq!(decide(ColorChoice::Never, true, false, false), PLAIN);
    }

    #[test]
    fn plain_style_leaves_text_alone() {
        assert_eq!(PLAIN.risk("✕"), "✕");
        assert_eq!(
            decide(ColorChoice::Always, false, false, false).ok("✓"),
            "\x1b[32m✓\x1b[0m"
        );
    }
}
