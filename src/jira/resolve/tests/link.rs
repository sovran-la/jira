use super::super::*;
use crate::jira::issues::IssueRef;

fn link_types() -> Vec<LinkType> {
    [
        ("Blocks", "is blocked by", "blocks"),
        ("Relates", "relates to", "relates to"),
        ("Duplicate", "is duplicated by", "duplicates"),
    ]
    .into_iter()
    .map(|(name, inward, outward)| LinkType {
        id: Some(name.to_lowercase()),
        name: name.into(),
        inward: inward.into(),
        outward: outward.into(),
    })
    .collect()
}

#[test]
fn test_relation_outward_and_inward() {
    let types = link_types();
    let r = relation(&types, " Blocks ").unwrap();
    assert_eq!(
        (r.link_type.name.as_str(), r.direction),
        ("Blocks", Direction::Outward)
    );
    assert_eq!(r.phrase(), "blocks");
    assert!(!r.is_symmetric());

    let r = relation(&types, "IS BLOCKED BY").unwrap();
    assert_eq!(
        (r.link_type.name.as_str(), r.direction),
        ("Blocks", Direction::Inward)
    );
    assert_eq!(r.phrase(), "is blocked by");
}

#[test]
fn test_a_phrase_both_sides_share_is_outward_and_symmetric() {
    let r = relation(&link_types(), "relates to").unwrap();
    assert_eq!(r.direction, Direction::Outward);
    assert!(r.is_symmetric());
}

#[test]
fn test_relation_no_match_lists_every_phrase() {
    let err = relation(&link_types(), "causes").unwrap_err();
    assert!(
        err.contains("no link type has the phrase \"causes\""),
        "{err}"
    );
    for line in [
        "- \"blocks\" / \"is blocked by\" (Blocks)",
        "- \"relates to\" / \"relates to\" (Relates)",
        "- \"duplicates\" / \"is duplicated by\" (Duplicate)",
    ] {
        assert!(err.contains(line), "{line} in {err}");
    }
}

#[test]
fn test_relation_matching_several_types_is_ambiguous() {
    let mut types = link_types();
    types.push(LinkType {
        id: Some("x".into()),
        name: "Blocker".into(),
        inward: "is blocked by".into(),
        outward: "blocks".into(),
    });
    let err = relation(&types, "blocks").unwrap_err();
    assert!(err.contains("more than one link type"), "{err}");
    assert!(
        err.contains("(Blocks)") && err.contains("(Blocker)"),
        "{err}"
    );
    assert!(!err.contains("Relates"), "{err}");
}

#[test]
fn test_link_ends_put_from_inward_for_an_outward_phrase() {
    assert_eq!(
        link_ends(Direction::Outward, "ENG-1", "ENG-2"),
        LinkEnds {
            inward_issue: "ENG-1",
            outward_issue: "ENG-2"
        }
    );
    assert_eq!(
        link_ends(Direction::Inward, "ENG-1", "ENG-2"),
        LinkEnds {
            inward_issue: "ENG-2",
            outward_issue: "ENG-1"
        }
    );
}

#[test]
fn test_reading_an_entry() {
    let other = IssueRef {
        key: "ENG-2".into(),
        ..Default::default()
    };
    let outward = IssueLink {
        outward_issue: Some(other.clone()),
        ..Default::default()
    };
    assert_eq!(reading(&outward), Some((Direction::Outward, &other)));
    let inward = IssueLink {
        inward_issue: Some(other.clone()),
        ..Default::default()
    };
    assert_eq!(reading(&inward), Some((Direction::Inward, &other)));
    assert_eq!(reading(&IssueLink::default()), None);
}
