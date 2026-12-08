use crossterm::style::Color;
use std::path::Path;

pub use style::{SyntaxStyle, SyntaxStyles};

mod builtin;
mod color;
mod completion;
mod custom;
mod decorations;
mod error;
mod plugin_decorations;
mod statusline;
mod style;

pub use completion::CompletionTheme;
pub use custom::ThemePackage;
pub use decorations::DecorationTheme;
pub use error::ThemeError;
pub use plugin_decorations::{PluginDecorationOverride, PluginDecorationOverrides};
pub use statusline::StatusLineTheme;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BaseColors {
    pub foreground: Color,
    pub background: Color,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchColors {
    pub foreground: Color,
    pub background: Color,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Theme {
    pub name: String,
    pub package: Option<ThemePackage>,
    pub base: BaseColors,
    pub float_background: Color,
    pub code_background: Color,
    pub search_match: MatchColors,
    pub search_current: MatchColors,
    pub substitute: MatchColors,
    pub selection: MatchColors,
    pub bracket_match: MatchColors,
    pub status: MatchColors,
    pub line_number: Color,
    pub non_text: Color,
    pub special_key: Color,
    pub git_add: Color,
    pub git_change: Color,
    pub git_delete: Color,
    pub git_staged_add: Color,
    pub git_staged_change: Color,
    pub git_staged_delete: Color,
    pub diagnostic_error: Color,
    pub diagnostic_warning: Color,
    pub diagnostic_information: Color,
    pub diagnostic_hint: Color,
    pub completion: CompletionTheme,
    pub decorations: DecorationTheme,
    pub plugin_decorations: PluginDecorationOverrides,
    pub statusline: StatusLineTheme,
    pub syntax: SyntaxStyles,
}

impl Theme {
    pub fn load(name: &str, themes_dir: &Path) -> Result<Self, ThemeError> {
        match Self::from_file(name, themes_dir) {
            Ok(theme) => Ok(theme),
            Err(error) if error.is_not_found() => Self::named(name).ok_or(error),
            Err(error) => match Self::named(name) {
                Some(theme) => Ok(theme),
                None => Err(error),
            },
        }
    }

    pub fn validate(name: &str, themes_dir: &Path) -> Result<(), ThemeError> {
        match Self::from_file(name, themes_dir) {
            Ok(_) => Ok(()),
            Err(error) if error.is_not_found() => Self::named(name).map(|_| ()).ok_or(error),
            Err(error) => Err(error),
        }
    }

    pub fn sign_color(&self, sign: &crate::frame::Sign) -> Color {
        match sign {
            crate::frame::Sign::Git(sign) => self.git_sign_color(*sign),
            crate::frame::Sign::Conflict => self.diagnostic_error,
            crate::frame::Sign::Diagnostic(severity) => self.diagnostic_color(*severity),
            crate::frame::Sign::Plugin(sign) => sign.style.accent,
            crate::frame::Sign::Debug(sign) => match sign {
                crate::frame::DebugSign::Breakpoint => self.diagnostic_error,
                crate::frame::DebugSign::Unverified => self.non_text,
                crate::frame::DebugSign::Current => self.diagnostic_warning,
            },
        }
    }

    pub fn diagnostic_color(&self, severity: crate::frame::DiagnosticSeverity) -> Color {
        match severity {
            crate::frame::DiagnosticSeverity::Error => self.diagnostic_error,
            crate::frame::DiagnosticSeverity::Warning => self.diagnostic_warning,
            crate::frame::DiagnosticSeverity::Information => self.diagnostic_information,
            crate::frame::DiagnosticSeverity::Hint => self.diagnostic_hint,
        }
    }

    pub fn diagnostic_line_number_background(
        &self,
        severity: crate::frame::DiagnosticSeverity,
    ) -> Color {
        color::blend(
            self.diagnostic_color(severity),
            self.base.background,
            color::DIAGNOSTIC_LINE_NUMBER_ALPHA,
        )
    }

    fn git_sign_color(&self, sign: crate::frame::GitSign) -> Color {
        match sign {
            crate::frame::GitSign::Add | crate::frame::GitSign::Untracked => self.git_add,
            crate::frame::GitSign::Change | crate::frame::GitSign::ChangeDelete => self.git_change,
            crate::frame::GitSign::Delete | crate::frame::GitSign::TopDelete => self.git_delete,
            crate::frame::GitSign::StagedAdd => self.git_staged_add,
            crate::frame::GitSign::StagedChange | crate::frame::GitSign::StagedChangeDelete => {
                self.git_staged_change
            }
            crate::frame::GitSign::StagedDelete | crate::frame::GitSign::StagedTopDelete => {
                self.git_staged_delete
            }
        }
    }
}

impl Default for Theme {
    fn default() -> Self {
        Self::default_theme()
    }
}
