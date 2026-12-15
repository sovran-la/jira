//! Seeded random markdown built from the supported constructs, nested in
//! every combination: the output is always schema-valid and never panics.
//! The generator and PRNG are hand-rolled so a failure reproduces from the
//! printed seed and case number alone.

use crate::adf::markdown_to_adf;

use super::SITE;
use super::validity::check_doc;

const SEED: u64 = 0x5EED_ADF0_2026_1212;
const CASES: usize = 4000;

/// SplitMix64: tiny, fast, and good enough to spread choices.
pub(super) struct Rng(u64);

impl Rng {
    pub(super) fn new(seed: u64) -> Self {
        Rng(seed)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    pub(super) fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    pub(super) fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len())]
    }
}

const WORDS: &[&str] = &[
    "alpha",
    "beta",
    "ENG-12",
    "OPS-3",
    "UTF-8",
    "snake_case",
    "x",
    "Done!",
    "a#b",
    "AT&T",
    "&amp;",
    "50%",
    "1.",
    "\\*",
    "é",
    "\u{a0}",
    "https://acme.atlassian.net/browse/ENG-7",
    "https://example.com/p?q=1",
];

const SPANS: &[&str] = &[
    "**{}**",
    "*{}*",
    "_{}_",
    "~~{}~~",
    "***{}***",
    "`{}`",
    "[{}](https://example.com/l)",
    "[{}](https://acme.atlassian.net/browse/ENG-9)",
    "![{}](https://example.com/i.png)",
    "<https://example.com/auto>",
    "!{}",
    "{}!",
];

/// One line of inline markdown.
fn inline(rng: &mut Rng) -> String {
    let count = 1 + rng.below(5);
    let mut out = String::new();
    for i in 0..count {
        if i > 0 {
            out.push_str(rng.pick(&[" ", " ", " ", ""]));
        }
        let word = rng.pick(WORDS);
        if rng.below(3) == 0 {
            out.push_str(&rng.pick(SPANS).replace("{}", word));
        } else {
            out.push_str(word);
        }
    }
    out
}

/// One block, as lines, nested at most `depth` more levels.
fn block(rng: &mut Rng, depth: usize) -> Vec<String> {
    let choices = if depth == 0 { 6 } else { 9 };
    match rng.below(choices) {
        0 | 1 => {
            let mut lines = vec![inline(rng)];
            if rng.below(4) == 0 {
                let last = lines.len() - 1;
                lines[last].push_str(rng.pick(&["  ", "\\", ""]));
                lines.push(inline(rng));
            }
            lines
        }
        2 => vec![format!("{} {}", "#".repeat(1 + rng.below(6)), inline(rng))],
        3 => {
            let fence = rng.pick(&["```", "```rust", "~~~"]);
            let close = &fence[..3];
            vec![fence.to_string(), inline(rng), close.to_string()]
        }
        4 => vec![rng.pick(&["---", "***", "* * *"]).to_string()],
        5 => table(rng),
        6 => quote(rng, depth - 1),
        _ => list(rng, depth - 1),
    }
}

/// Up to four blocks separated by blank lines.
fn blocks(rng: &mut Rng, depth: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for i in 0..1 + rng.below(4) {
        if i > 0 {
            lines.push(String::new());
        }
        lines.extend(block(rng, depth));
    }
    lines
}

fn table(rng: &mut Rng) -> Vec<String> {
    let columns = 1 + rng.below(3);
    let row = |rng: &mut Rng| {
        let cells: Vec<String> = (0..columns)
            .map(|_| match rng.below(4) {
                0 => String::new(),
                _ => inline(rng).replace('|', "\\|"),
            })
            .collect();
        format!("| {} |", cells.join(" | "))
    };
    let mut lines = vec![row(rng), format!("|{}", "---|".repeat(columns))];
    for _ in 0..rng.below(3) {
        lines.push(row(rng));
    }
    lines
}

fn quote(rng: &mut Rng, depth: usize) -> Vec<String> {
    blocks(rng, depth)
        .into_iter()
        .map(|line| {
            if line.is_empty() {
                ">".to_string()
            } else {
                format!("> {line}")
            }
        })
        .collect()
}

fn list(rng: &mut Rng, depth: usize) -> Vec<String> {
    let ordered = rng.below(2) == 0;
    let mut lines = Vec::new();
    for i in 0..1 + rng.below(3) {
        let marker = if ordered {
            format!("{}. ", i + 1)
        } else {
            "- ".to_string()
        };
        let indent = " ".repeat(marker.len());
        for (j, line) in blocks(rng, depth).into_iter().enumerate() {
            lines.push(match (j, line.is_empty()) {
                (0, _) => format!("{marker}{line}"),
                (_, true) => String::new(),
                _ => format!("{indent}{line}"),
            });
        }
    }
    lines
}

/// The `n`th generated document for `seed`.
pub(super) fn document(rng: &mut Rng) -> String {
    blocks(rng, 3).join("\n")
}

#[test]
fn test_generated_markdown_always_gives_valid_adf() {
    let mut rng = Rng::new(SEED);
    for case in 0..CASES {
        let markdown = document(&mut rng);
        let doc = markdown_to_adf(&markdown, SITE, &super::projects());
        if let Err(problem) = check_doc(&doc) {
            panic!("case {case} (seed {SEED:#x}): {problem}\n--- markdown ---\n{markdown}");
        }
    }
}

#[test]
fn test_generator_covers_the_risky_nesting() {
    // Guards the generator itself: without these shapes, the test above
    // would pass vacuously.
    let mut rng = Rng::new(SEED);
    let docs: Vec<String> = (0..CASES).map(|_| document(&mut rng)).collect();
    for needle in ["> #", "> ---", "> > ", "- > ", "> | ", "  # ", "  | "] {
        assert!(
            docs.iter().any(|d| d.contains(needle)),
            "no generated document contains {needle:?}"
        );
    }
}
