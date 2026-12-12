//! The terminal `Asker`: shows a Question on the error output and reads the Answer from the
//! standard input. Ctrl-C or the end of input stops the run.

use std::io::{BufRead, Read};

use async_trait::async_trait;
use rulelink_app::Error;
use rulelink_app::input::TextError;
use rulelink_app::recipe::{Answer, Asker, Question, QuestionKind, Reply, yes_no};

use crate::presenter::Presenter;

/// Longest line read for one Answer. A longer one is cut: it cannot be a sensible Answer.
const MAX_LINE_BYTES: u64 = 64 * 1024;

/// Asks Questions in the terminal, writing through the command's [`Presenter`].
pub struct TerminalAsker<'p, 'a> {
    out: &'p mut Presenter<'a>,
}

impl<'p, 'a> TerminalAsker<'p, 'a> {
    pub fn new(out: &'p mut Presenter<'a>) -> Self {
        Self { out }
    }

    fn show(&mut self, question: &Question) -> Result<(), Error> {
        self.out
            .prompt_line(&format!("{}: {}", question.id, question.text))?;
        match &question.kind {
            QuestionKind::Text => {}
            QuestionKind::YesNo => self.out.prompt_line("Type yes or no.")?,
            QuestionKind::Choice { options, multiple } => {
                for (number, option) in options.iter().enumerate() {
                    self.out
                        .prompt_line(&format!("  {}. {}", number + 1, option.label))?;
                }
                self.out.prompt_line(if *multiple {
                    "Type the numbers of one or more options, separated by commas."
                } else {
                    "Type the number of an option."
                })?;
            }
        }
        self.out.prompt_mark()
    }
}

#[async_trait(?Send)]
impl Asker for TerminalAsker<'_, '_> {
    async fn ask(&mut self, question: &Question) -> Result<Reply, Error> {
        loop {
            self.show(question)?;
            let line = match read_line().await? {
                Typed::Line(line) => line,
                Typed::TooLong => {
                    self.out
                        .notice("the line is longer than 64 KiB: type a shorter Answer")?;
                    continue;
                }
                Typed::NotText => {
                    self.out
                        .notice("the line is not UTF-8 text: type the Answer again")?;
                    continue;
                }
                Typed::Nothing => {
                    // Leave the person's terminal on a new line.
                    self.out.prompt_line("")?;
                    return Ok(Reply::Cancelled);
                }
            };
            match parse(&question.kind, &line) {
                Ok(answer) => {
                    return Ok(Reply::Answer {
                        answer,
                        in_advance: false,
                    });
                }
                Err(problem) => self.out.notice(&problem)?,
            }
        }
    }

    /// A message may hold several lines, such as every invalid proposal of a file: each is
    /// shown on its own line.
    fn warn(&mut self, message: &str) -> Result<(), Error> {
        message.lines().try_for_each(|line| self.out.notice(line))
    }
}

/// What the person typed.
enum Typed {
    /// One line, without its line break.
    Line(String),
    /// A line longer than [`MAX_LINE_BYTES`], read to its end and dropped.
    TooLong,
    /// A line that is not UTF-8 text.
    NotText,
    /// End of input, or Ctrl-C.
    Nothing,
}

/// One line of the standard input. It is read on its own thread so that Ctrl-C is heard
/// meanwhile; the process ends soon after, so the thread is not joined.
async fn read_line() -> Result<Typed, Error> {
    let (send, receive) = tokio::sync::oneshot::channel();
    std::thread::spawn(move || {
        let _ = send.send(read_bounded(&mut std::io::stdin().lock()));
    });
    tokio::select! {
        read = receive => match read {
            Ok(Ok(typed)) => Ok(typed),
            Err(_) => Ok(Typed::Nothing),
            Ok(Err(err)) => Err(Error::Internal(format!("cannot read the terminal: {err}"))),
        },
        _ = tokio::signal::ctrl_c() => Ok(Typed::Nothing),
    }
}

/// One line of `input`, at most [`MAX_LINE_BYTES`] long. The rest of a longer line is read
/// and dropped, so it is not taken for the next Answer.
fn read_bounded(input: &mut impl BufRead) -> std::io::Result<Typed> {
    let mut bytes = Vec::new();
    let count = input
        .by_ref()
        .take(MAX_LINE_BYTES)
        .read_until(b'\n', &mut bytes)?;
    if count == 0 {
        return Ok(Typed::Nothing);
    }
    if bytes.ends_with(b"\n") || u64::try_from(count).is_ok_and(|n| n < MAX_LINE_BYTES) {
        return Ok(line(bytes));
    }
    let mut rest = Vec::new();
    loop {
        rest.clear();
        let read = input
            .by_ref()
            .take(MAX_LINE_BYTES)
            .read_until(b'\n', &mut rest)?;
        if read == 0 || rest.ends_with(b"\n") {
            return Ok(Typed::TooLong);
        }
    }
}

/// The line without its line break, if it is text within [`MAX_LINE_BYTES`].
fn line(mut bytes: Vec<u8>) -> Typed {
    if bytes.ends_with(b"\n") {
        bytes.pop();
    }
    if bytes.ends_with(b"\r") {
        bytes.pop();
    }
    match rulelink_app::input::text(bytes, MAX_LINE_BYTES) {
        Ok(text) => Typed::Line(text),
        Err(TextError::TooLarge { .. }) => Typed::TooLong,
        Err(TextError::NotUtf8) => Typed::NotText,
    }
}

/// What the person typed, as an Answer: the text as typed, `yes` or `no`, or the identifiers
/// of the options whose numbers they typed. A typing mistake is said here and asked again;
/// whether the Answer is acceptable is for the Recipe to decide.
fn parse(kind: &QuestionKind, line: &str) -> Result<Answer, String> {
    match kind {
        QuestionKind::Text => Ok(Answer::Text(line.to_owned())),
        QuestionKind::YesNo => yes_no(line)
            .map(Answer::YesNo)
            .ok_or_else(|| format!("`{}`: type yes or no", line.trim())),
        QuestionKind::Choice { options, multiple } => {
            let chosen = line
                .split([',', ' '])
                .filter(|part| !part.is_empty())
                .map(|part| {
                    part.parse::<usize>()
                        .ok()
                        .and_then(|n| n.checked_sub(1))
                        .and_then(|index| options.get(index))
                        .map(|option| option.id.clone())
                        .ok_or_else(|| {
                            format!(
                                "`{part}` is not the number of an option (1 to {})",
                                options.len()
                            )
                        })
                })
                .collect::<Result<Vec<_>, _>>()?;
            match (chosen.len(), multiple) {
                (0, _) => Err("type the number of an option".to_owned()),
                (1, _) | (_, true) => Ok(Answer::Choice(chosen)),
                (_, false) => Err("choose only one option".to_owned()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use rulelink_app::recipe::Choice;

    use super::*;

    fn choice(multiple: bool) -> QuestionKind {
        let option = |id: &str| Choice {
            id: id.to_owned(),
            label: format!("Label of {id}"),
        };
        QuestionKind::Choice {
            options: vec![option("FAC-1"), option("FAC-2"), option("FAC-3")],
            multiple,
        }
    }

    #[test]
    fn numbers_become_the_identifiers_of_the_options() {
        assert_eq!(
            parse(&choice(true), "1, 3"),
            Ok(Answer::Choice(vec!["FAC-1".to_owned(), "FAC-3".to_owned()]))
        );
        assert_eq!(
            parse(&choice(false), " 2 "),
            Ok(Answer::Choice(vec!["FAC-2".to_owned()]))
        );
    }

    #[test]
    fn a_typing_mistake_is_asked_again() {
        assert!(parse(&choice(false), "1,2").is_err());
        assert!(parse(&choice(true), "4").is_err());
        assert!(parse(&choice(true), "0").is_err());
        assert!(parse(&choice(true), "").is_err());
        assert!(parse(&QuestionKind::YesNo, "maybe").is_err());
    }

    #[test]
    fn text_is_kept_as_typed_and_yes_no_is_normalised() {
        assert_eq!(
            parse(&QuestionKind::Text, " a = b "),
            Ok(Answer::Text(" a = b ".to_owned()))
        );
        assert_eq!(parse(&QuestionKind::YesNo, "Y"), Ok(Answer::YesNo(true)));
        assert_eq!(parse(&QuestionKind::YesNo, "no"), Ok(Answer::YesNo(false)));
    }

    #[test]
    fn the_rest_of_an_over_long_line_is_not_the_next_answer() {
        let long = "x".repeat(usize::try_from(MAX_LINE_BYTES).unwrap_or(0) * 2);
        let mut input = std::io::Cursor::new(format!("{long}\nnext\n"));
        assert!(matches!(read_bounded(&mut input), Ok(Typed::TooLong)));
        assert!(matches!(read_bounded(&mut input), Ok(Typed::Line(l)) if l == "next"));
        assert!(matches!(read_bounded(&mut input), Ok(Typed::Nothing)));
    }

    #[test]
    fn the_line_break_is_not_part_of_the_answer() {
        let typed = |bytes: &[u8]| match line(bytes.to_vec()) {
            Typed::Line(text) => text,
            _ => panic!("expected a line"),
        };
        assert_eq!(typed(b"proposals.json\r\n"), "proposals.json");
        assert_eq!(typed(b"last line"), "last line");
    }

    #[test]
    fn a_line_that_is_not_text_is_asked_again() {
        assert!(matches!(line(vec![b'a', 0xff, b'\n']), Typed::NotText));
    }
}
