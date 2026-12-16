//! The only place the CLI writes (docs/architecture/00, section 9.4). A command says what
//! kind of message it has; where each kind goes, and how it is made safe for a terminal, is
//! decided here only. A message may quote a rules file, a file name or an argument.

use std::fmt::{Display, Write as _};
use std::io::Write;

use rulelink_app::{Error, Notice, Warning};
use serde::Serialize;

/// Writes what a command has to say.
pub struct Presenter<'a> {
    out: &'a mut dyn Write,
    err: &'a mut dyn Write,
    verbose: bool,
}

impl<'a> Presenter<'a> {
    /// A presenter writing logs to `out`, warnings and errors to `err`.
    pub fn new(out: &'a mut dyn Write, err: &'a mut dyn Write) -> Self {
        Self {
            out,
            err,
            verbose: false,
        }
    }

    /// The same presenter, writing also what only `--verbose` asks for.
    #[must_use]
    pub fn verbose(mut self, verbose: bool) -> Self {
        self.verbose = verbose;
        self
    }

    /// One line of what a command reports, followed by a line break. Every control
    /// character is escaped, so the message stays one line. A Finding is logged whatever its
    /// severity: it is the result of `check`, not a failure of the command.
    pub fn log(&mut self, message: impl Display) -> Result<(), Error> {
        let line = escaped(&message.to_string(), &[]);
        self.write_out(&line)
    }

    /// A report for programs, serialised as JSON. The control characters that JSON lets a
    /// string hold raw (DEL and U+0080 to U+009F) become `\u` escapes, so the parsed values
    /// do not change.
    pub fn json(&mut self, report: &impl Serialize) -> Result<(), Error> {
        let json = serde_json::to_string_pretty(report)
            .map_err(|e| Error::Internal(format!("cannot write the report: {e}")))?;
        // The only other raw control characters of `json` are the line breaks of its layout.
        self.write_out(&escaped_in_json(&json))
    }

    /// The help or version text, which this program alone writes. It is printed as it is:
    /// never pass anything read from outside.
    pub fn help(&mut self, text: &str) -> Result<(), Error> {
        self.write_out(text)
    }

    /// Something about `rulelink.toml` that does not stop the command, on one line.
    pub fn warn(&mut self, warning: &Warning) -> Result<(), Error> {
        let warning = escaped(&warning.to_string(), &[]);
        writeln!(self.err, "rulelink: warning: rulelink.toml: {warning}")
            .map_err(|e| unwritable(&e))
    }

    /// Something about the run that does not stop it, on one line.
    pub fn notice(&mut self, message: &str) -> Result<(), Error> {
        let message = escaped(message, &[]);
        writeln!(self.err, "rulelink: warning: {message}").map_err(|e| unwritable(&e))
    }

    /// What the command should know about how the Remote was used. One that only answers
    /// `--verbose` is written only then, and is no warning.
    pub fn remote(&mut self, notice: &Notice) -> Result<(), Error> {
        if !notice.is_verbose() {
            return self.notice(&notice.to_string());
        }
        if !self.verbose {
            return Ok(());
        }
        let message = escaped(&notice.to_string(), &[]);
        writeln!(self.err, "rulelink: {message}").map_err(|e| unwritable(&e))
    }

    /// One line of a Question asked in the terminal. It goes to the error output, so the
    /// standard output keeps only the result.
    pub fn prompt_line(&mut self, line: &str) -> Result<(), Error> {
        let line = escaped(line, &[]);
        writeln!(self.err, "{line}").map_err(|e| unwritable(&e))
    }

    /// The mark after which the person types, without a line break.
    pub fn prompt_mark(&mut self) -> Result<(), Error> {
        write!(self.err, "> ")
            .and_then(|()| self.err.flush())
            .map_err(|e| unwritable(&e))
    }

    /// Why `name` failed. A failure may list several problems, so line breaks (`\n` or
    /// `\r\n`) and tabs are kept; every other control character is escaped. A value quoted
    /// by the failure can therefore still add a line here.
    pub fn error(&mut self, name: &str, failure: &dyn Display) {
        let failure = failure.to_string().replace("\r\n", "\n");
        let failure = escaped(&failure, &['\n', '\t']);
        // The exit code still tells the failure if the error output cannot be written.
        let _ = writeln!(self.err, "{name}: {failure}");
    }

    fn write_out(&mut self, text: &str) -> Result<(), Error> {
        writeln!(self.out, "{text}").map_err(|e| unwritable(&e))
    }
}

/// `text` with every control character not in `kept` written as an escape, such as `\n`.
fn escaped(text: &str, kept: &[char]) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_control() && !kept.contains(&c) {
            out.extend(c.escape_default());
        } else {
            out.push(c);
        }
    }
    out
}

fn escaped_in_json(json: &str) -> String {
    let mut out = String::with_capacity(json.len());
    for c in json.chars() {
        if c.is_control() && c != '\n' {
            // Every control character is below U+00A0: four hexadecimal digits hold it.
            // Writing to a `String` cannot fail.
            let _ = write!(out, "\\u{:04x}", u32::from(c));
        } else {
            out.push(c);
        }
    }
    out
}

fn unwritable(cause: &std::io::Error) -> Error {
    Error::Internal(format!("cannot write the output: {cause}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A line break, a terminal escape, a tab and a C1 control character.
    const HOSTILE: &str = "a\nb\u{1b}\tc\u{9b}";

    /// What `say` writes to the standard and error outputs.
    fn written(say: impl FnOnce(&mut Presenter<'_>)) -> (String, String) {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        say(&mut Presenter::new(&mut out, &mut err));
        let text = |bytes| String::from_utf8(bytes).unwrap_or_else(|e| panic!("{e}"));
        (text(out), text(err))
    }

    #[test]
    fn a_logged_line_stays_one_line_without_control_characters() {
        let (out, _) = written(|p| p.log(HOSTILE).unwrap_or_else(|e| panic!("{e}")));
        assert_eq!(out, "a\\nb\\u{1b}\\tc\\u{9b}\n");
    }

    #[test]
    fn an_error_keeps_its_lines_and_tabs_only() {
        let (_, err) = written(|p| p.error("rulelink", &HOSTILE));
        assert_eq!(err, "rulelink: a\nb\\u{1b}\tc\\u{9b}\n");
    }

    /// The TOML parser quotes the line at fault with its `\r` when the file uses CRLF.
    #[test]
    fn an_error_reads_a_windows_line_ending_as_a_line_break() {
        let (_, err) = written(|p| p.error("rulelink", &"a\r\nb\rc"));
        assert_eq!(err, "rulelink: a\nb\\rc\n");
    }

    #[test]
    fn json_escapes_raw_control_characters_and_keeps_its_layout() {
        let report = std::collections::BTreeMap::from([("file", "a\u{7f}\u{9b}")]);
        let (out, _) = written(|p| p.json(&report).unwrap_or_else(|e| panic!("{e}")));
        assert_eq!(out, "{\n  \"file\": \"a\\u007f\\u009b\"\n}\n");
    }

    #[test]
    fn logs_and_diagnostics_go_to_their_own_output() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let mut presenter = Presenter::new(&mut out, &mut err);
        presenter.log("result").unwrap_or_else(|e| panic!("{e}"));
        presenter
            .warn(&Warning::new("a.b", "`a.b` is deprecated"))
            .unwrap_or_else(|e| panic!("{e}"));
        presenter.error("rulelink", &"broken");
        assert_eq!(String::from_utf8_lossy(&out), "result\n");
        assert_eq!(
            String::from_utf8_lossy(&err),
            "rulelink: warning: rulelink.toml: `a.b` is deprecated\nrulelink: broken\n"
        );
    }
}
