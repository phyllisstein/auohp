use std::str::FromStr;

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use lazy_regex::{regex_captures, regex_switch};
use office_oxide::{
    Document,
    format::DocumentFormat,
    ir::{Element, InlineContent},
};
use roman_numerals_rs::RomanNumeral;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Debug, Deserialize)]
pub enum TranscriptionArtifact {
    PDF,
    Word {
        pub created: DateTime<Utc>,
        pub modified: DateTime<Utc>,
        pub filename: String,
    },
    Whisper,
}

#[derive(Serialize, Debug, Deserialize)]
pub struct Transcription {
    pub kind: TranscriptionArtifact,
    pub filename: String,
    pub paragraphs: Vec<Paragraph>,
    pub timings: Vec<Timing>,
}

#[derive(Serialize, Debug, Deserialize)]
pub struct Paragraph {
    pub text: String,
    pub index: usize,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Timing {
    pub tape_number: Option<usize>,
    pub index: usize,
    pub start_time: Option<f64>,
}

pub struct InterviewMetadata {
    pub interviewer: String,
    pub narrator: String,
    pub date: Option<DateTime<Utc>>,
    pub nunber: Option<i32>,
}

pub fn extract_cover_metadata(document: &Document) {
    todo!()
}

pub fn parse_word_transcription(document: &Document) -> Result<Transcription> {
    let contents = document.to_ir();
    // TODO: True of #026; check against others.
    let body_section = contents.sections.get(1).context("")?;

    let mut paragraphs: Vec<Paragraph> = Vec::new();
    let mut timings: Vec<Timing> = Vec::new();
    for (idx, element) in body_section.elements.iter().enumerate() {
        if let Element::Paragraph(graf_el) = element {
            let mut text = String::new();

            for inline in &graf_el.content {
                if let InlineContent::Text(span) = inline {
                    text.push_str(&span.text);
                }
            }

            paragraphs.push(Paragraph { text, index: idx });
        }

        if let Element::TextBox(box_el) = element {
            let mut t = Timing {
                tape_number: None,
                index: idx,
                start_time: None,
            };

            for inner_el in &box_el.content {
                if let Element::Paragraph(box_graf) = inner_el {
                    for inline in &box_graf.content {
                        if let InlineContent::Text(inline_text) = inline {
                            regex_switch!(&inline_text.text,
                                r#"Tape (?<tape_roman>[IV]+)"# => {
                                    let tape_number = tape_roman.parse::<RomanNumeral>().unwrap().as_u16() as usize;
                                    t.tape_number = Some(tape_number);
                                },
                                r#"(?<h>\d\d):(?<m>\d\d):(?<s>\d\d)"# => {
                                    let mut start_time = 0.;
                                    start_time += f64::from_str(s).unwrap_or_default();
                                    start_time += f64::from_str(m).unwrap_or_default() * 60.;
                                    start_time += f64::from_str(h).unwrap_or_default() * 60. * 60.;
                                    t.start_time = Some(start_time);
                                },
                            );
                        }
                    }
                }
            }

            timings.push(t);
        }
    }

    Ok(Transcription {
        kind: TranscriptionArtifact::Word,
        filename: "026.doc".into(),
        paragraphs,
        timings,
    })
}
