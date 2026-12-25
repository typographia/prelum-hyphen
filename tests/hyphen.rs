use prelum_hyphen::{Hyphenation, Inserted};

/// Enter a pattern given as text: a digit in the text is the value of the gap
/// before the next letter, and "." is the edge of the word.
fn pattern(h: &mut Hyphenation, language: u8, text: &[u8]) {
    let mut letters = Vec::new();
    let mut values = vec![0u8];
    for &c in text {
        if c.is_ascii_digit() {
            *values.last_mut().expect("a value is always open") = c - b'0';
        } else {
            letters.push(if c == b'.' { 0 } else { c });
            values.push(0);
        }
    }
    h.insert_pattern(language, &letters, &values)
        .expect("the helper keeps the lists in step");
}

#[test]
fn a_pattern_with_a_leading_level_hyphenates_number() {
    let mut h = Hyphenation::new();
    pattern(&mut h, 0, b"4m1b");
    assert_eq!(h.hyphenate(0, b"number", 2, 3)[3], 1);
}

#[test]
fn rule_success_a_pattern_marks_the_positions_it_gives() {
    let mut h = Hyphenation::new();
    pattern(&mut h, 0, b"a1b");
    assert_eq!(h.hyphenate(0, b"abc", 1, 1), [0, 1, 0, 0]);
}

#[test]
fn rule_failure_a_pattern_marks_the_positions_it_gives_1() {
    // A digit before the edge of the word is dropped: there is no letter on
    // one side of the gap (tex.web:18809).
    let mut h = Hyphenation::new();
    pattern(&mut h, 0, b"3.ab");
    assert_eq!(h.hyphenate(0, b"abc", 1, 1), [0, 0, 0, 0]);
}

#[test]
fn rule_success_a_pattern_is_entered_once() {
    let mut h = Hyphenation::new();
    pattern(&mut h, 0, b"a1b");
    let again = h.insert_pattern(0, b"ab", &[0, 1, 0]).expect("shape");
    assert_eq!(again, Inserted::Duplicate);
}

#[test]
fn rule_failure_a_pattern_is_entered_once_1() {
    // The duplicate is reported but stored, so the second value wins.
    let mut h = Hyphenation::new();
    pattern(&mut h, 0, b"a1b");
    pattern(&mut h, 0, b"a2b");
    assert_eq!(h.hyphenate(0, b"abc", 1, 1), [0, 2, 0, 0]);
}

#[test]
fn rule_success_the_highest_value_wins() {
    let mut h = Hyphenation::new();
    pattern(&mut h, 0, b"a1b");
    pattern(&mut h, 0, b"a3bc");
    assert_eq!(h.hyphenate(0, b"abc", 1, 1), [0, 3, 0, 0]);
}

#[test]
fn rule_failure_the_highest_value_wins_1() {
    // With one pattern the gap keeps that pattern's value.
    let mut h = Hyphenation::new();
    pattern(&mut h, 0, b"a1b");
    assert_eq!(h.hyphenate(0, b"abc", 1, 1), [0, 1, 0, 0]);
}

#[test]
fn rule_success_an_exception_replaces_the_patterns() {
    let mut h = Hyphenation::new();
    pattern(&mut h, 0, b"a1b");
    h.insert_exception(0, b"abc", &[2]);
    assert_eq!(h.hyphenate(0, b"abc", 1, 1), [0, 0, 1, 0]);
}

#[test]
fn rule_failure_an_exception_replaces_the_patterns_1() {
    // The exception is for another word, so the patterns decide.
    let mut h = Hyphenation::new();
    pattern(&mut h, 0, b"a1b");
    h.insert_exception(0, b"abd", &[2]);
    assert_eq!(h.hyphenate(0, b"abc", 1, 1), [0, 1, 0, 0]);
}

#[test]
fn rule_success_the_edges_are_not_hyphenated() {
    // \lefthyphenmin 2 clears the break after the first letter.
    let mut h = Hyphenation::new();
    pattern(&mut h, 0, b"a1b");
    assert_eq!(h.hyphenate(0, b"abc", 2, 1), [0, 0, 0, 0]);
}

#[test]
fn rule_failure_the_edges_are_not_hyphenated_1() {
    // One letter on each side is enough for the inner break.
    let mut h = Hyphenation::new();
    pattern(&mut h, 0, b"a1b");
    assert_eq!(h.hyphenate(0, b"abc", 1, 1), [0, 1, 0, 0]);
}

#[test]
fn rule_success_each_language_has_its_own_patterns() {
    let mut h = Hyphenation::new();
    pattern(&mut h, 1, b"a1b");
    assert_eq!(h.hyphenate(0, b"abc", 1, 1), [0, 0, 0, 0]);
}

#[test]
fn rule_failure_each_language_has_its_own_patterns_1() {
    let mut h = Hyphenation::new();
    pattern(&mut h, 1, b"a1b");
    assert_eq!(h.hyphenate(1, b"abc", 1, 1), [0, 1, 0, 0]);
}

#[test]
fn rule_success_hyphenate_into_reuses_a_caller_buffer() {
    let mut h = Hyphenation::new();
    pattern(&mut h, 0, b"a1b");
    let mut buffer = Vec::with_capacity(64);
    h.hyphenate_into(0, b"abc", 1, 1, &mut buffer);
    assert_eq!(buffer, [0, 1, 0, 0]);
    let capacity = buffer.capacity();
    h.hyphenate_into(0, b"ab", 1, 1, &mut buffer);
    assert_eq!(buffer, [0, 1, 0]);
    assert_eq!(buffer.capacity(), capacity);
    assert_eq!(buffer, h.hyphenate(0, b"ab", 1, 1));
}

#[test]
fn rule_success_hyphenate_into_clears_old_values_and_honours_exceptions() {
    let mut h = Hyphenation::new();
    h.insert_exception(0, b"abcdef", &[2, 4]);
    let mut buffer = vec![9, 9, 9, 9, 9, 9, 9];
    h.hyphenate_into(0, b"abcdef", 0, 0, &mut buffer);
    assert_eq!(buffer, [0, 0, 1, 0, 1, 0, 0]);
    h.hyphenate_into(0, b"ab", 0, 0, &mut buffer);
    assert_eq!(buffer, [0, 0, 0]);
    assert_eq!(buffer.len(), 3);
}

#[test]
fn rule_success_exceptions_replace_in_place_and_look_up_fast() {
    let mut h = Hyphenation::new();
    for i in 0..32u8 {
        h.insert_exception(0, format!("word{i:02}").as_bytes(), &[1]);
    }
    h.insert_exception(0, b"word07", &[2, 3]);
    assert_eq!(h.exceptions(0).len(), 32);
    assert_eq!(h.exceptions(0)[7].0, b"word07");
    assert_eq!(h.exceptions(0)[7].1, vec![2, 3]);
    let mut out = Vec::new();
    h.hyphenate_into(0, b"word07", 0, 0, &mut out);
    assert_eq!(out, [0, 0, 1, 1, 0, 0, 0]);
    assert_eq!(h.hyphenate(0, b"word07", 0, 0), out);
}
