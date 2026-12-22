//! L2: hyphenation.
//!
//! `\patterns` fills a trie per language and `\hyphenation` an exception list;
//! `hyphenate` reads both, as `tex.web`'s `hyphenate` does (tex.web:18127).
//!
//! The trie here is an arena with sorted children, not the packed sequential
//! table `init_trie` builds (tex.web:18837).  Packing is a memory layout: the
//! two find the same patterns, which is the behaviour this crate promises.

use std::collections::HashMap;

/// The languages `\language` can select (tex.web:18257).
pub const LANGUAGES: usize = 256;

/// The longest pattern the scanner keeps (tex.web:18758).
pub const MAX_PATTERN: usize = 63;

/// The value list does not have one entry more than the letter list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ShapeError;

/// What entering a pattern did.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Inserted {
    /// The pattern was new.
    New,
    /// The pattern was already there.  TeX reports "Duplicate pattern" and
    /// stores the new values anyway (tex.web:18817).
    Duplicate,
}

/// One node of a language's trie.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
struct Node {
    /// Children, sorted by character, as the linked trie keeps them.
    children: Vec<(u8, u32)>,
    /// Hyphen values: (distance back from the last letter, value).  TeX packs
    /// these into `hyf_distance`, `hyf_num` and `hyf_next`.
    ops: Vec<(u8, u8)>,
}

/// One language's patterns and exceptions.
#[derive(Clone, Default, Debug)]
struct Language {
    /// The arena.  Node 0 is the root, created on first use.
    nodes: Vec<Node>,
    /// Exception words with their hyphen positions, replacing an entry with
    /// the same word.
    exceptions: Vec<(Vec<u8>, Vec<u8>)>,
    /// Word -> index into `exceptions`, for constant-time lookup on the hot
    /// hyphenation path while `exceptions()` keeps insertion order.
    exception_index: HashMap<Vec<u8>, usize>,
    /// e-TeX's `\savinghyphcodes` (etex.ch:6230): the `\lccode` values that
    /// were in force when `\patterns` last ran for this language, used
    /// instead of the current ones when a paragraph forms its words.
    hyph_codes: Option<[u8; 256]>,
}

impl Language {
    fn child(&self, node: usize, c: u8) -> Option<usize> {
        let children = &self.nodes[node].children;
        children
            .binary_search_by_key(&c, |&(ch, _)| ch)
            .ok()
            .map(|i| children[i].1 as usize)
    }

    /// Emit every pattern below `node`, depth first in character order.
    fn walk(&self, node: usize, letters: &mut Vec<u8>, out: &mut Vec<(Vec<u8>, Vec<u8>)>) {
        let n = &self.nodes[node];
        if !n.ops.is_empty() {
            let mut values = vec![0u8; letters.len() + 1];
            for &(offset, value) in &n.ops {
                values[letters.len() - usize::from(offset)] = value;
            }
            out.push((letters.clone(), values));
        }
        for &(c, child) in &n.children {
            letters.push(c);
            self.walk(child as usize, letters, out);
            letters.pop();
        }
    }

    fn child_or_insert(&mut self, node: usize, c: u8) -> usize {
        match self.nodes[node]
            .children
            .binary_search_by_key(&c, |&(ch, _)| ch)
        {
            Ok(i) => self.nodes[node].children[i].1 as usize,
            Err(i) => {
                let id = self.nodes.len() as u32;
                self.nodes.push(Node::default());
                self.nodes[node].children.insert(i, (c, id));
                id as usize
            }
        }
    }
}

/// The hyphenation tables: one trie and one exception list per language.
#[derive(Clone, Debug)]
pub struct Hyphenation {
    languages: Vec<Language>,
}

impl Default for Hyphenation {
    fn default() -> Self {
        Self::new()
    }
}

impl Hyphenation {
    /// Every language starts with no patterns and no exceptions.
    #[must_use]
    pub fn new() -> Self {
        Self {
            languages: vec![Language::default(); LANGUAGES],
        }
    }

    /// Enter one pattern for `language`.
    ///
    /// `letters` is the pattern with the edge of the word written as 0, and
    /// `values` has one entry per gap: `values[0]` is before the first letter
    /// and `values[letters.len()]` after the last, which is `hyf[0..=k]` of
    /// new_patterns (tex.web:18787).
    pub fn insert_pattern(
        &mut self,
        language: u8,
        letters: &[u8],
        values: &[u8],
    ) -> Result<Inserted, ShapeError> {
        if values.len() != letters.len() + 1 {
            return Err(ShapeError);
        }
        if letters.is_empty() {
            return Ok(Inserted::New);
        }
        let k = letters.len();
        let mut values = values.to_vec();
        // An edge of the word carries no hyphen (tex.web:18809).
        if letters[0] == 0 {
            values[0] = 0;
        }
        if letters[k - 1] == 0 {
            values[k] = 0;
        }
        let ops: Vec<(u8, u8)> = (0..=k)
            .rev()
            .filter(|&l| values[l] != 0)
            .map(|l| ((k - l) as u8, values[l]))
            .collect();

        let lang = &mut self.languages[language as usize];
        if lang.nodes.is_empty() {
            lang.nodes.push(Node::default());
        }
        let mut q = 0;
        for &c in letters {
            q = lang.child_or_insert(q, c);
        }
        let duplicate = !lang.nodes[q].ops.is_empty();
        lang.nodes[q].ops = ops;
        Ok(if duplicate {
            Inserted::Duplicate
        } else {
            Inserted::New
        })
    }

    /// Enter a hyphenation exception: the word's hyphen positions, each a
    /// break between character `p` and `p+1` (tex.web:18210).
    pub fn insert_exception(&mut self, language: u8, word: &[u8], positions: &[u8]) {
        let lang = &mut self.languages[language as usize];
        if let Some(&at) = lang.exception_index.get(word) {
            lang.exceptions[at].1 = positions.to_vec();
        } else {
            let at = lang.exceptions.len();
            let key = word.to_vec();
            lang.exceptions.push((key.clone(), positions.to_vec()));
            lang.exception_index.insert(key, at);
        }
    }

    /// Every pattern in `language`, as the letter string and its values.
    ///
    /// The trie keeps only the non-zero values, packed as distances back from
    /// the end of the pattern, so this is the inverse of `insert_pattern`:
    /// replaying the result rebuilds the same trie.  A pattern whose values are
    /// all zero has no effect on hyphenation and is not reported.
    #[must_use]
    pub fn patterns(&self, language: u8) -> Vec<(Vec<u8>, Vec<u8>)> {
        let lang = &self.languages[usize::from(language)];
        let mut out = Vec::new();
        if !lang.nodes.is_empty() {
            lang.walk(0, &mut Vec::new(), &mut out);
        }
        out
    }

    /// The exceptions of `language`, in the order they were entered.
    #[must_use]
    pub fn exceptions(&self, language: u8) -> &[(Vec<u8>, Vec<u8>)] {
        &self.languages[usize::from(language)].exceptions
    }

    /// Keep `codes` as `language`'s hyphenation codes, replacing any earlier
    /// ones: e-TeX's `\savinghyphcodes` does this when `\patterns` runs
    /// (etex.ch:6246).  A table of zeros is kept too -- it makes every
    /// character a non-letter for hyphenation, which is what TeX stores when
    /// every `\lccode` was zero.
    pub fn set_hyph_codes(&mut self, language: u8, codes: [u8; 256]) {
        self.languages[usize::from(language)].hyph_codes = Some(codes);
    }

    /// The hyphenation codes saved for `language`, if `\patterns` ran while
    /// `\savinghyphcodes` was positive.
    #[must_use]
    pub fn hyph_codes(&self, language: u8) -> Option<&[u8; 256]> {
        self.languages[usize::from(language)].hyph_codes.as_ref()
    }

    /// The hyphen values of `word`: `result[p]` is the value of a break
    /// between character `p` and `p+1`, and `result[0]` and `result[n]` are
    /// always zero.
    ///
    /// `word` must already be lowercased through `\lccode`, as the paragraph
    /// builder does.  A word with an exception takes its positions and no
    /// patterns are consulted; the edge minima then clear the ends.
    #[must_use]
    pub fn hyphenate(&self, language: u8, word: &[u8], left: u8, right: u8) -> Vec<u8> {
        let mut hyf = Vec::with_capacity(word.len() + 1);
        self.hyphenate_into(language, word, left, right, &mut hyf);
        hyf
    }

    /// The same result as [`Self::hyphenate`], reusing `hyf`'s allocation.
    ///
    /// `hyf` is cleared and resized to `word.len() + 1`; a caller that walks
    /// many words keeps one buffer instead of allocating per word.
    pub fn hyphenate_into(
        &self,
        language: u8,
        word: &[u8],
        left: u8,
        right: u8,
        hyf: &mut Vec<u8>,
    ) {
        let n = word.len();
        hyf.clear();
        hyf.resize(n + 1, 0);
        let hyf = &mut hyf[..];
        let lang = &self.languages[language as usize];

        let found = if let Some(&at) = lang.exception_index.get(word) {
            let (_, positions) = &lang.exceptions[at];
            for &p in positions {
                if let Some(slot) = hyf.get_mut(p as usize) {
                    *slot = 1;
                }
            }
            true
        } else {
            false
        };

        // trie_char(cur_lang+1) <> qi(cur_lang): no patterns for this language.
        if !found && lang.nodes.len() > 1 {
            // hc[0] = 0, hc[1..=n] = word, hc[n+1] = 0, hc[n+2] = 256.
            let hc = |i: usize| -> u16 {
                if i == 0 || i == n + 1 {
                    0
                } else if i <= n {
                    u16::from(word[i - 1])
                } else {
                    256
                }
            };
            let last = n as i64 - i64::from(right) + 1;
            let mut j = 0i64;
            while j <= last {
                let mut node = 0;
                let mut l = j as usize;
                loop {
                    let c = hc(l);
                    if c > 255 {
                        break;
                    }
                    let Some(child) = lang.child(node, c as u8) else {
                        break;
                    };
                    for &(distance, value) in &lang.nodes[child].ops {
                        let at = l as i64 - i64::from(distance);
                        if at >= 0 {
                            if let Some(slot) = hyf.get_mut(at as usize) {
                                *slot = (*slot).max(value);
                            }
                        }
                    }
                    node = child;
                    l += 1;
                }
                j += 1;
            }
        }

        // found: for j:=0 to l_hyf-1 do hyf[j]:=0;
        //        for j:=0 to r_hyf-1 do hyf[hn-j]:=0
        for j in 0..(left as usize).min(hyf.len()) {
            hyf[j] = 0;
        }
        for j in 0..(right as usize).min(hyf.len()) {
            hyf[n - j] = 0;
        }
    }
}
