//! Round trips: markdown → ADF → markdown → ADF gives the first ADF again,
//! and the rendered markdown is a fixed point, over every supported construct.

use super::assert_round_trip;

const CORPUS: &[&str] = &[
    // Empty and whitespace.
    "",
    "   \n\n  ",
    // Paragraphs and breaks.
    "Hello world",
    "one\ntwo soft",
    "first paragraph\n\nsecond paragraph",
    "hard  \nbreak",
    "hard\\\nbreak",
    "a\\\n\\\nb",
    "line <br> break",
    "x<br/>y",
    // Headings.
    "# One\n\n## Two\n\n### Three\n\n#### Four\n\n##### Five\n\n###### Six",
    "Setext\n======\n\nOther\n-----",
    "# Ends with #\\#",
    "# **Bold** heading with `code`",
    "#",
    // Marks.
    "**bold** *italic* ~~struck~~ `code`",
    "__bold__ _italic_ ~single~",
    "***both***",
    "**bold *nested italic* bold**",
    "**a*b***_c_",
    "**use `foo` here**",
    "**bold with [a link](https://example.com) inside**",
    "[**bold link**](https://example.com)",
    "[link with `code`](https://example.com/x)",
    "*one* *two*",
    "`` code with ` backtick ``",
    "` leading and trailing `",
    "a`b`c",
    "**ENG-12 bold key**",
    "intra**word**bold and in*tra*word",
    // Links.
    "[text](https://example.com)",
    "[text](https://example.com/a_(b))",
    "[spaces](<https://example.com/a b>)",
    "[back\\\\slash](https://example.com/a\\\\b)",
    "<https://example.com/auto>",
    "<https://example.com/a_b_c>",
    "<mailto:someone@example.com>",
    "<someone@example.com>",
    "[](https://example.com/empty)",
    "![alt text](https://example.com/i.png)",
    "![](https://example.com/i.png)",
    "[ENG-12](https://acme.atlassian.net/browse/ENG-12)",
    "<https://acme.atlassian.net/browse/ENG-12>",
    // Smart links.
    "See ENG-12 and OPS-3.",
    "ENG-12",
    "(ENG-12)",
    "https://acme.atlassian.net/browse/ENG-12",
    "see https://acme.atlassian.net/browse/ENG-12?focusedCommentId=1#c.",
    "http://ACME.atlassian.net/browse/ENG-12",
    "https://other.atlassian.net/browse/ENG-12",
    "branch feature/ENG-12-fix and ENG-12x and eng-12",
    "`ENG-12` stays code",
    "ENG-1 ENG-2 ENG-3",
    "x-ENG-1 and ENG_X-2",
    "[https://acme.atlassian.net/browse/ENG-12](https://acme.atlassian.net/browse/ENG-12)x",
    "x[https://acme.atlassian.net/browse/ENG-12](https://acme.atlassian.net/browse/ENG-12)",
    "**https://acme.atlassian.net/browse/ENG-7**1.",
    "https://acme.atlassian.net/browse/ENG-7?a=1x and ENG-7_",
    // Escaping.
    "\\# not a heading",
    "\\- not a list\\\n\\+ nor this\\\n1\\. nor this",
    "\\> not a quote",
    "literal \\*stars\\* and \\_underscores\\_ and snake_case_name",
    "brackets \\[x\\] and pipes \\| and tildes \\~ and \\<tag>",
    "&amp; &copy; AT&T &#35;",
    "back\\\\slash",
    "\\`not code\\`",
    "2024\\. not a list",
    "a\n=",
    "trailing \\\\",
    "<div>\n*html* block\n</div>",
    "inline <span>html</span> here",
    "<!-- comment -->",
    // Lists.
    "- one\n- two\n- three",
    "* star\n* list",
    "1. one\n2. two\n3. three",
    "3. three\n4. four",
    "0. zero",
    "- outer\n  - inner\n    - innermost\n- back",
    "1. first\n   - nested bullet\n2. second\n   1. nested ordered",
    "- item\n\n  second paragraph\n- next",
    "- item with code:\n\n  ```rust\n  fn main() {}\n  ```",
    // Rewritten to schema-valid nesting; outputs pinned in `nesting.rs`.
    "- > quote in list",
    "-\n- empty first item",
    "- a\n\n\n- b",
    "- one\n\n* two lists",
    "1. one\n\n1) two lists",
    "- a\n  3. not start one",
    "10. ten\n11. eleven\n    continued",
    // Code blocks.
    "```\nplain\n```",
    "```rust\nfn main() {\n    println!(\"hi\");\n}\n```",
    "```js extra info\nx\n```",
    "````\n```\nnested fence\n```\n````",
    "```\n\n```",
    "```\nends with blank\n\n```",
    "    indented code",
    "~~~python\ntilde fence\n~~~",
    // Quotes and rules.
    "> quoted",
    "> quote\n>\n> two paragraphs",
    "> - list in quote\n> - two",
    // Unwrapped to one quote; pinned in `nesting.rs`.
    "> outer\n>\n> > inner",
    "> ```\n> code in quote\n> ```",
    "---",
    "above\n\n***\n\nbelow",
    // Tables.
    "| a | b |\n|---|---|\n| 1 | 2 |",
    "| **bold** | `code` | [link](https://example.com) |\n|---|---|---|\n| ENG-12 | ~~s~~ | *em* |",
    "| a | b |\n|---|---|\n| only one |",
    "| a |\n|---|\n| pipe \\| in cell |",
    "| a |\n|---|\n| `code \\| pipe` |",
    "| a |\n|---|\n| line<br>break |",
    "| a | b |\n|:--|--:|\n|  |  |",
    // Rows become paragraphs; pinned in `nesting.rs`.
    "- | in | list |\n  |---|---|\n  | 1 | 2 |",
    // Windows line endings.
    "a\r\nb\r\n\r\nc  \r\nd",
    "```\r\none\r\ntwo\r\n```",
    "- a\r\n  - b\r\n",
    "| a |\r\n|---|\r\n| b |\r\n",
    // Everything together.
    "# Release ENG-12\n\nShip **today**, see [docs](https://example.com/docs).\n\n- [ ] not a task\n- step `two`\n  1. sub\n\n> note\n\n```sh\nmake\n```\n\n| k | v |\n|---|---|\n| a | b |\n\n---\n\nDone.",
];

#[test]
fn test_every_corpus_entry_round_trips() {
    for markdown in CORPUS {
        assert_round_trip(markdown);
    }
}

#[test]
fn test_deep_nesting_round_trips_and_is_capped() {
    let deep_quote = format!("{} deep", ">".repeat(200));
    assert_round_trip(&deep_quote);
    let mut deep_list = String::new();
    for depth in 0..60 {
        deep_list.push_str(&"  ".repeat(depth));
        deep_list.push_str("- level\n");
    }
    assert_round_trip(&deep_list);
}
