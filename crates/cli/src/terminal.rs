//! The terminal `Asker`: shows a Question on the error output and reads the Answer from the
//! standard input. Ctrl-C or the end of input stops the run.

use std::io::{BufRead, Read};

use async_trait::async_trait;
use rulelink_app::Error;
use rulelink_app::recipe::{Answer, Asker, Question, QuestionKind, Reply};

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
            let Some(line) = read_line().await? else {
                // Leave the person's terminal on a new line.
                self.out.prompt_line("")?;
                return Ok(Reply::Cancelled);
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

    fn warn(&mut self, message: &str) -> Result<(), Error> {
        self.out.notice(message)
    }
}

/// One line of the standard input without its line break, or `None` at the end of input or
/// on Ctrl-C. The line is read on its own thread so that Ctrl-C is heard meanwhile; the
/// process ends soon after, so the thread is not joined.
async fn read_line() -> Result<Option<String>, Error> {
    let (send, receive) = tokio::sync::oneshot::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let read = std::io::stdin()
            .lock()
            .take(MAX_LINE_BYTES)
            .read_until(b'\n', &mut bytes);
        let _ = send.send(read.map(|count| (count > 0).then_some(bytes)));
    });
    tokio::select! {
        read = receive => match read {
            Ok(Ok(Some(bytes))) => Ok(Some(text(&bytes))),
            Ok(Ok(None)) | Err(_) => Ok(None),
            Ok(Err(err)) => Err(Error::Internal(format!("cannot read the terminal: {err}"))),
        },
        _ = tokio::signal::ctrl_c() => Ok(None),
    }
}

fn text(bytes: &[u8]) -> String {
    let line = String::from_utf8_lossy(bytes);
    let line = line.strip_suffix('\n').unwrap_or(&line);
    line.strip_suffix('\r').unwrap_or(line).to_owned()
}

/// What the person typed, as an Answer: the text as typed, `yes` or `no`, or the identifiers
/// of the options whose numbers they typed. A typing mistake is said here and asked again;
/// whether the Answer is acceptable is for the Recipe to decide.
fn parse(kind: &QuestionKind, line: &str) -> Result<Answer, String> {
    match kind {
        QuestionKind::Text => Ok(Answer(vec![line.to_owned()])),
        QuestionKind::YesNo => match line.trim().to_ascii_lowercase().as_str() {
            "y" | "yes" => Ok(Answer(vec!["yes".to_owned()])),
            "n" | "no" => Ok(Answer(vec!["no".to_owned()])),
            _ => Err(format!("`{}`: type yes or no", line.trim())),
        },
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
                (1, _) | (_, true) => Ok(Answer(chosen)),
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
            Ok(Answer(vec!["FAC-1".to_owned(), "FAC-3".to_owned()]))
        );
        assert_eq!(
            parse(&choice(false), " 2 "),
            Ok(Answer(vec!["FAC-2".to_owned()]))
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
            Ok(Answer(vec![" a = b ".to_owned()]))
        );
        assert_eq!(
            parse(&QuestionKind::YesNo, "Y"),
            Ok(Answer(vec!["yes".to_owned()]))
        );
    }

    #[test]
    fn the_line_break_is_not_part_of_the_answer() {
        assert_eq!(text(b"proposals.json\r\n"), "proposals.json");
        assert_eq!(text(b"last line"), "last line");
    }
}
