//! Typed subset of the FGA master BattleConfigFile and AutoSkillCommand formats.
use anyhow::{bail, ensure, Context, Result};
use fgo_domain::{Action, Evidence, Region, Script, Target, Turn};
use serde::{Deserialize, Serialize};
use std::iter::Peekable;
use std::str::Chars;

pub const UPSTREAM: &str = "1baf9e41bc32c5645bd4ebf251c3455d66dcfce1";
pub const PRIORITY: &str = "WB, WA, WQ, B, A, Q, RB, RA, RQ";
fn target_code(t: &Target) -> &'static str {
    match t {
        Target::Ally1 => "1",
        Target::Ally2 => "2",
        Target::Ally3 => "3",
        Target::Left => "7",
        Target::Right => "8",
        Target::Transform => "M",
        Target::Ch2A => "[Ch2A]",
        Target::Ch2B => "[Ch2B]",
        Target::Ch3A => "[Ch3A]",
        Target::Ch3B => "[Ch3B]",
        Target::Ch3C => "[Ch3C]",
    }
}
fn target(q: &mut Peekable<Chars<'_>>) -> Result<Option<Target>> {
    let t = match q.peek() {
        Some('1') => Target::Ally1,
        Some('2') => Target::Ally2,
        Some('3') => Target::Ally3,
        Some('7') => Target::Left,
        Some('8') => Target::Right,
        Some('M') => Target::Transform,
        Some('[') => {
            q.next();
            let mut key = String::new();
            loop {
                let c = q.next().context("unclosed special target")?;
                if c == ']' {
                    break;
                }
                key.push(c);
            }
            return Ok(Some(match key.as_str() {
                "Ch2A" => Target::Ch2A,
                "Ch2B" => Target::Ch2B,
                "Ch3A" => Target::Ch3A,
                "Ch3B" => Target::Ch3B,
                "Ch3C" => Target::Ch3C,
                _ => bail!("unknown special target {key}"),
            }));
        }
        _ => return Ok(None),
    };
    q.next();
    Ok(Some(t))
}
fn position(n: u8) -> Result<u8> {
    ensure!((1..=3).contains(&n), "position must be 1..3");
    Ok(n)
}
fn next_position(q: &mut Peekable<Chars<'_>>) -> Result<u8> {
    position(
        q.next()
            .and_then(|c| c.to_digit(10))
            .context("expected a position")? as u8,
    )
}
fn parse_turn(s: &str) -> Result<Vec<Action>> {
    let mut q = s.chars().peekable();
    let mut actions = Vec::new();
    while let Some(c) = q.next() {
        actions.push(match c {
            'a'..='i' => {
                let i = c as u8 - b'a';
                let mut targets = Vec::new();
                if q.peek() == Some(&'(') {
                    q.next();
                    while q.peek() != Some(&')') {
                        targets.push(
                            target(&mut q)?.context("expected target or closing parenthesis")?,
                        );
                    }
                    q.next();
                } else if let Some(t) = target(&mut q)? {
                    targets.push(t);
                }
                Action::Skill {
                    seat: i / 3 + 1,
                    skill: i % 3 + 1,
                    targets,
                }
            }
            'j'..='l' => Action::Master {
                skill: c as u8 - b'j' + 1,
                target: target(&mut q)?,
            },
            'x' => Action::Swap {
                front: next_position(&mut q)?,
                back: next_position(&mut q)?,
            },
            't' => Action::Target {
                enemy: next_position(&mut q)?,
            },
            '4'..='6' => Action::Np {
                seat: c as u8 - b'4' + 1,
            },
            'o' => Action::Spell {
                seat: next_position(&mut q)?,
            },
            'n' => {
                let n = q
                    .next()
                    .and_then(|c| c.to_digit(10))
                    .context("missing card count")?;
                ensure!(n <= 2, "card count must be 0..2");
                Action::CardsBefore { count: n as u8 }
            }
            '0' => Action::NoOp,
            other => bail!("unknown FGA command {other}"),
        });
    }
    Ok(actions)
}
pub fn parse(command: &str) -> Result<Script> {
    let mut turns = Vec::new();
    for (wave, s) in command.split(",#,").enumerate() {
        for t in s.split(',') {
            turns.push(Turn {
                wave: u32::try_from(wave + 1)?,
                actions: parse_turn(t)?,
            });
        }
    }
    Ok(Script { turns })
}
pub fn encode(script: &Script) -> Result<String> {
    ensure!(!script.turns.is_empty(), "empty plan");
    let mut out = String::new();
    let mut wave = 0;
    for t in &script.turns {
        if wave == t.wave && wave > 0 {
            out.push(',')
        } else {
            ensure!(t.wave == wave + 1, "wave order is invalid");
            if wave > 0 {
                out.push_str(",#,")
            }
            wave = t.wave;
        }
        for (index, a) in t.actions.iter().enumerate() {
            match a {
                Action::Skill {
                    seat,
                    skill,
                    targets,
                } => {
                    out.push((b'a' + (position(*seat)? - 1) * 3 + position(*skill)? - 1) as char);
                    if targets.len() > 1 {
                        out.push('(')
                    }
                    for target in targets {
                        out.push_str(target_code(target))
                    }
                    if targets.len() > 1 {
                        out.push(')')
                    }
                }
                Action::Master { skill, target } => {
                    out.push((b'j' + position(*skill)? - 1) as char);
                    if let Some(t) = target {
                        out.push_str(target_code(t))
                    }
                }
                Action::Swap { front, back } => {
                    out.push_str(&format!("x{}{}", position(*front)?, position(*back)?))
                }
                Action::Spell { seat } => out.push_str(&format!("o{}", position(*seat)?)),
                Action::Target { enemy } => out.push_str(&format!("t{}", position(*enemy)?)),
                Action::Np { seat } => out.push((b'4' + position(*seat)? - 1) as char),
                Action::CardsBefore { count } => {
                    ensure!(*count <= 2, "invalid cards before NP");
                    out.push_str(&format!("n{count}"))
                }
                Action::FaceCards { count } => {
                    ensure!(
                        index + 1 == t.actions.len() && (1..=3).contains(count),
                        "face cards must end a turn"
                    );
                    if index == 0 {
                        out.push('0')
                    }
                }
                Action::NoOp => out.push('0'),
            }
        }
    }
    Ok(out)
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Settings {
    pub name: String,
    #[serde(default)]
    pub support_servants: Vec<String>,
    #[serde(default)]
    pub support_ces: Vec<String>,
    #[serde(default)]
    pub mlb: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct File {
    pub autoskill_name: String,
    pub autoskill_cmd: String,
    pub autoskill_notes: String,
    pub autoskill_party: String,
    pub raid_delay_seconds: String,
    pub shuffle_cards_wave: i32,
    pub card_priority: String,
    pub support_pref_servant_list: Vec<String>,
    pub support_pref_ce_list: Vec<String>,
    pub support_pref_ce_mlb: bool,
    pub battle_config_server: String,
}
impl Default for File {
    fn default() -> Self {
        Self {
            autoskill_name: "--".into(),
            autoskill_cmd: String::new(),
            autoskill_notes: String::new(),
            autoskill_party: "-1".into(),
            raid_delay_seconds: "3".into(),
            shuffle_cards_wave: 3,
            card_priority: PRIORITY.into(),
            support_pref_servant_list: vec![],
            support_pref_ce_list: vec![],
            support_pref_ce_mlb: false,
            battle_config_server: String::new(),
        }
    }
}
pub fn decode_file(bytes: &[u8]) -> Result<File> {
    let value: serde_json::Value = serde_json::from_slice(bytes)?;
    let obj = value
        .as_object()
        .context("FGA configuration must be an object")?;
    ensure!(
        obj.values().all(|v| !v.is_object()),
        "expected one flat battle configuration"
    );
    let file: File = serde_json::from_value(value)?;
    parse(&file.autoskill_cmd)?;
    Ok(file)
}
#[derive(Clone, Debug, Serialize)]
pub struct Export {
    pub file: File,
    pub autoskill_cmd: String,
    pub evidence: Evidence,
    pub upstream: &'static str,
}
pub fn export(
    region: Region,
    script: &Script,
    settings: Settings,
    evidence: Evidence,
) -> Result<Export> {
    let command = encode(script)?;
    let waves = script.turns.last().context("missing final turn")?.wave as usize;
    let mut notes: Vec<String> = evidence
        .assumptions
        .iter()
        .chain(&evidence.uncertainties)
        .cloned()
        .collect();
    if evidence.face_cards > 0 {
        notes.push(format!("Requires {} face card(s)", evidence.face_cards));
    }
    let file = File {
        autoskill_name: settings.name,
        autoskill_cmd: command.clone(),
        autoskill_notes: notes.join("\n"),
        autoskill_party: "-1".into(),
        raid_delay_seconds: "3".into(),
        shuffle_cards_wave: 3,
        card_priority: vec![PRIORITY; waves].join("\n"),
        support_pref_servant_list: settings.support_servants,
        support_pref_ce_list: settings.support_ces,
        support_pref_ce_mlb: settings.mlb,
        battle_config_server: match region {
            Region::JP => "Jp",
            Region::NA => "En",
            Region::CN => "Cn",
            Region::TW => "Tw",
            Region::KR => "Kr",
        }
        .into(),
    };
    Ok(Export {
        file,
        autoskill_cmd: command,
        evidence,
        upstream: UPSTREAM,
    })
}
