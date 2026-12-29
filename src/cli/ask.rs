//! Questions with an answer you pick with the arrow keys, or type.

use super::paint::{bold, command, dim};
use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers, poll, read};
use crossterm::{cursor, execute, queue, terminal};
use std::io::{self, Write, stdout};
use std::time::Duration;

/// Keys arrive one by one while this is around, and things go back to normal afterwards.
pub struct Raw;

impl Raw {
    pub fn new() -> io::Result<Raw> {
        terminal::enable_raw_mode()?;
        execute!(stdout(), cursor::Hide)?;
        Ok(Raw)
    }
}

impl Drop for Raw {
    fn drop(&mut self) {
        let _ = terminal::disable_raw_mode();
        let _ = execute!(stdout(), cursor::Show);
    }
}

pub fn key(wait: Duration) -> io::Result<Option<KeyCode>> {
    if !poll(wait)? {
        return Ok(None);
    }
    Ok(match read()? {
        Event::Key(KeyEvent { code: KeyCode::Char('c' | 'd'), modifiers: KeyModifiers::CONTROL, .. }) => Some(KeyCode::Esc),
        Event::Key(event) if event.is_press() => Some(event.code),
        _ => None,
    })
}

/// Lines that can be drawn over again.
#[derive(Default)]
pub struct Canvas {
    tall: u16,
}

impl Canvas {
    pub fn draw(&mut self, lines: &[String]) -> io::Result<()> {
        let mut out = stdout().lock();
        // A picture that's taller than the window would leave copies of itself behind.
        let (_, room) = terminal::size().unwrap_or((80, 24));
        let lines = &lines[..lines.len().min(usize::from(room.saturating_sub(1)))];
        if self.tall > 0 {
            queue!(out, cursor::MoveUp(self.tall))?;
        }
        for line in lines {
            queue!(out, cursor::MoveToColumn(0))?;
            write!(out, "{line}")?;
            queue!(out, terminal::Clear(terminal::ClearType::UntilNewLine))?;
            write!(out, "\r\n")?;
        }
        queue!(out, terminal::Clear(terminal::ClearType::FromCursorDown))?;
        self.tall = lines.len() as u16;
        out.flush()
    }
}

/// Something to pick, in two parts: its name, and a few words about it.
#[derive(Clone)]
pub struct Choice {
    pub name: String,
    pub says: String,
}

impl Choice {
    pub fn new(name: impl Into<String>, says: impl Into<String>) -> Choice {
        Choice { name: name.into(), says: says.into() }
    }
}

/// Pick one. The list can grow while you look at it. Escape means none of them.
pub fn pick(title: &str, hint: &str, mut choices: impl FnMut() -> Vec<Choice>) -> io::Result<Option<usize>> {
    let _raw = Raw::new()?;
    let mut canvas = Canvas::default();
    let mut at = 0;
    loop {
        let list = choices();
        at = at.min(list.len().saturating_sub(1));
        let wide = list.iter().map(|one| super::paint::width(&one.name)).max().unwrap_or(0).max(12);
        let mut lines = vec![String::new(), format!("  {}", bold(title)), String::new()];
        for (i, one) in list.iter().enumerate() {
            let name = super::paint::pad(&one.name, wide + 2);
            lines.push(if i == at { format!("  {} {}{}", command("›"), bold(&name), dim(&one.says)) } else { format!("    {name}{}", dim(&one.says)) });
        }
        lines.extend([String::new(), format!("  {}", dim(hint))]);
        canvas.draw(&lines)?;
        match key(Duration::from_millis(250))? {
            Some(KeyCode::Up | KeyCode::Char('k')) => at = at.checked_sub(1).unwrap_or(list.len().saturating_sub(1)),
            Some(KeyCode::Down | KeyCode::Char('j') | KeyCode::Tab) => at = if at + 1 >= list.len() { 0 } else { at + 1 },
            Some(KeyCode::Char(digit @ '1'..='9')) if (digit as usize - '1' as usize) < list.len() => return done(canvas, title, &list, Some(digit as usize - '1' as usize)),
            Some(KeyCode::Enter) if !list.is_empty() => return done(canvas, title, &list, Some(at)),
            Some(KeyCode::Esc | KeyCode::Char('q')) => return done(canvas, title, &list, None),
            _ => {}
        }
    }
}

/// Leave the question and its answer behind, and nothing else.
fn done(mut canvas: Canvas, title: &str, list: &[Choice], picked: Option<usize>) -> io::Result<Option<usize>> {
    let answer = picked.map_or(dim("never mind"), |i| command(&list[i].name));
    canvas.draw(&[format!("  {} {answer}", bold(title))])?;
    Ok(picked)
}

/// A line of text, with something already filled in for when enter is enough.
pub fn line(title: &str, suggested: &str) -> io::Result<String> {
    print!("  {} {}", bold(title), if suggested.is_empty() { String::new() } else { dim(&format!("({suggested}) ")) });
    stdout().flush()?;
    let mut answer = String::new();
    io::stdin().read_line(&mut answer)?;
    Ok(Some(answer.trim()).filter(|answer| !answer.is_empty()).unwrap_or(suggested).to_string())
}
