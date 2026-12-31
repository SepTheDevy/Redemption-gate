//! From the written line to the sounds of speech: English letter-to-sound rules after the US Naval Research
//! Laboratory's public set (NRL Report 7948, 1976), a list of the words they get wrong and the pauses of the
//! punctuation.
//!
//! The mouth cannot show whether an `s` is voiced, so the rules only have to be right about the shape of a sound.

use std::collections::HashMap;
use std::sync::LazyLock;

macro_rules! phones {
    ($($name:ident $code:literal),+ $(,)?) => {
        /// One sound of English speech.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum Phone { $($name),+ }

        impl Phone {
            pub const ALL: &'static [Phone] = &[$(Phone::$name),+];

            /// The code used in the tables of this file.
            #[cfg(test)]
            pub fn code(self) -> &'static str {
                match self { $(Phone::$name => $code),+ }
            }

            fn of(code: &str) -> Option<Phone> {
                match code { $($code => Some(Phone::$name),)+ _ => None }
            }
        }
    };
}

phones! {
    Aa "aa", Ae "ae", Ah "ah", Ao "ao", Aw "aw", Ax "ax", Ay "ay", Eh "eh", Er "er", Ey "ey", Ih "ih", Iy "iy",
    Ow "ow", Oy "oy", Uh "uh", Uw "uw",
    B "b", Ch "ch", D "d", Dh "dh", F "f", G "g", H "h", J "j", K "k", L "l", M "m", N "n", Ng "ng", P "p",
    R "r", S "s", Sh "sh", T "t", Th "th", V "v", W "w", Y "y", Z "z", Zh "zh",
}

impl Phone {
    pub fn vowel(self) -> bool {
        self <= Phone::Uw
    }

    /// Made with closed lips.
    pub fn lips_shut(self) -> bool {
        matches!(self, Phone::M | Phone::B | Phone::P)
    }
}

/// A spoken word.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub phones: Vec<Phone>,
    /// A small word that is hardly ever stressed.
    pub light: bool,
    /// How long the voice is likely to rest after it, in seconds (0: it runs on).
    pub rest: f32,
}

/// The words of a line in cp1252, without the stage directions in brackets.
pub fn words(text: &[u8]) -> Vec<Word> {
    let mut out = Vec::new();
    scan(text, true, &mut out);
    if out.is_empty() {
        scan(text, false, &mut out);
    }
    out
}

fn scan(text: &[u8], skip_asides: bool, out: &mut Vec<Word>) {
    let mut depth = 0u32;
    let mut i = 0;
    while i < text.len() {
        let c = text[i];
        if skip_asides && matches!(c, b'(' | b'<' | b'[') {
            depth += 1;
        } else if matches!(c, b')' | b'>' | b']') {
            depth = depth.saturating_sub(1);
        } else if depth == 0 && letter(c).is_some() {
            let from = i;
            while i < text.len()
                && (letter(text[i]).is_some() || (apostrophe(text[i]) && i + 1 < text.len()))
            {
                i += 1;
            }
            word(&text[from..i], out);
            continue;
        } else if depth == 0 && c.is_ascii_digit() {
            let from = i;
            while i < text.len() && text[i].is_ascii_digit() {
                i += 1;
            }
            number(&text[from..i], out);
            continue;
        } else if depth == 0
            && let Some(w) = out.last_mut()
        {
            w.rest = w.rest.max(match c {
                b'.' | b'!' | b'?' | 0x85 => 0.42,
                b';' | b':' | 0x96 | 0x97 => 0.3,
                b'-' if text.get(i + 1).is_none_or(|n| letter(*n).is_none()) => 0.3,
                b',' => 0.2,
                _ => 0.0,
            });
        }
        i += 1;
    }
}

fn apostrophe(c: u8) -> bool {
    matches!(c, b'\'' | 0x92 | 0xB4)
}

/// The plain small letters of a cp1252 letter.
fn letter(c: u8) -> Option<&'static str> {
    const PLAIN: &str = "abcdefghijklmnopqrstuvwxyz";
    if c.is_ascii_alphabetic() {
        let i = usize::from(c.to_ascii_lowercase() - b'a');
        return Some(&PLAIN[i..=i]);
    }
    Some(match c | 0x20 {
        _ if c == 0x8A || c == 0x9A => "sh",
        _ if c == 0x8E || c == 0x9E => "zh",
        _ if c == 0x8C || c == 0x9C => "e",
        _ if c == 0xDF => "ss",
        _ if c < 0xC0 || c == 0xD7 || c == 0xF7 => return None,
        0xE4 | 0xE6 => "e",
        0xE0..=0xE5 => "a",
        0xE7 => "s",
        0xE8..=0xEB => "e",
        0xEC..=0xEF => "i",
        0xF0 | 0xFE => "th",
        0xF1 => "n",
        0xF6 | 0xF8 => "er",
        0xF2..=0xF5 => "o",
        0xF9..=0xFC => "u",
        _ => "i",
    })
}

fn word(raw: &[u8], out: &mut Vec<Word>) {
    let shouted = raw.len() > 1
        && raw.iter().all(u8::is_ascii_uppercase)
        && !raw.iter().any(|c| b"AEIOUY".contains(c));
    let mut plain = String::new();
    for &c in raw {
        match letter(c) {
            Some(l) => plain.push_str(l),
            None => plain.push('\''),
        }
    }
    if shouted {
        for c in plain.chars() {
            out.extend(spoken(LETTERS[usize::from(c as u8 - b'a')], false));
        }
        return;
    }
    let phones = sounds(&plain);
    if !phones.is_empty() {
        out.push(Word {
            phones,
            light: LIGHT.split(' ').any(|w| w == plain),
            rest: 0.0,
        });
    }
}

/// How the letters are called.
const LETTERS: [&str; 26] = [
    "ey",
    "b iy",
    "s iy",
    "d iy",
    "iy",
    "eh f",
    "j iy",
    "ey ch",
    "ay",
    "j ey",
    "k ey",
    "eh l",
    "eh m",
    "eh n",
    "ow",
    "p iy",
    "k y uw",
    "aa r",
    "eh s",
    "t iy",
    "y uw",
    "v iy",
    "d ah b l y uw",
    "eh k s",
    "w ay",
    "z iy",
];

fn spoken(codes: &str, light: bool) -> Option<Word> {
    let phones: Vec<Phone> = codes.split(' ').filter_map(Phone::of).collect();
    (!phones.is_empty()).then_some(Word {
        phones,
        light,
        rest: 0.0,
    })
}

fn number(digits: &[u8], out: &mut Vec<Word>) {
    const ONES: [&str; 20] = [
        "z ih r ow",
        "w ah n",
        "t uw",
        "th r iy",
        "f ao r",
        "f ay v",
        "s ih k s",
        "s eh v ax n",
        "ey t",
        "n ay n",
        "t eh n",
        "ih l eh v ax n",
        "t w eh l v",
        "th er t iy n",
        "f ao r t iy n",
        "f ih f t iy n",
        "s ih k s t iy n",
        "s eh v ax n t iy n",
        "ey t iy n",
        "n ay n t iy n",
    ];
    const TENS: [&str; 8] = [
        "t w eh n t iy",
        "th er t iy",
        "f ao r t iy",
        "f ih f t iy",
        "s ih k s t iy",
        "s eh v ax n t iy",
        "ey t iy",
        "n ay n t iy",
    ];
    fn below_thousand(n: usize, out: &mut Vec<Word>) {
        if n >= 100 {
            out.extend(spoken(ONES[n / 100], false));
            out.extend(spoken("h ah n d r ax d", true));
        }
        match n % 100 {
            0 => {}
            r @ 1..20 => out.extend(spoken(ONES[r], false)),
            r => {
                out.extend(spoken(TENS[r / 10 - 2], false));
                if r % 10 > 0 {
                    out.extend(spoken(ONES[r % 10], false));
                }
            }
        }
    }
    let n = std::str::from_utf8(digits)
        .ok()
        .and_then(|d| d.parse().ok());
    match n {
        // A year is read in pairs.
        Some(n @ 1100..2000) => {
            below_thousand(n / 100, out);
            below_thousand(n % 100, out);
        }
        Some(n @ 1..100_000) if digits[0] != b'0' => {
            if n >= 1000 {
                below_thousand(n / 1000, out);
                out.extend(spoken("th aw z ax n d", false));
            }
            below_thousand(n % 1000, out);
        }
        _ => {
            for d in digits.iter().take(12) {
                out.extend(spoken(ONES[usize::from(d - b'0')], false));
            }
        }
    }
}

/// The sounds of a word in small letters and apostrophes.
pub fn sounds(word: &str) -> Vec<Phone> {
    let known = |w: &str| {
        WORDS
            .get(w)
            .map(|c| c.split(' ').filter_map(Phone::of).collect())
    };
    let whole = word.trim_matches('\'');
    let mut out: Vec<Phone> = if let Some(p) = known(word).or_else(|| known(whole)) {
        p
    } else if let Some((stem, end)) = word.rsplit_once('\'').filter(|(s, _)| !s.is_empty()) {
        let (stem, end) = match (stem.strip_suffix('n'), end) {
            (Some(s), "t") => (s, "ax n t"),
            (_, "ll") => (stem, "ax l"),
            (_, "re") => (stem, "ax r"),
            (_, "ve") => (stem, "v"),
            (_, "s") if hisses(stem) => (stem, "ih z"),
            (_, "s") => (stem, "z"),
            (_, "d") => (stem, "d"),
            (_, "m") => (stem, "m"),
            (_, "st") => (stem, "s t"),
            (_, "") => (stem, ""),
            _ => {
                let mut p = sounds(stem);
                p.extend(sounds(end));
                return p;
            }
        };
        let mut p = sounds(stem);
        p.extend(end.split(' ').filter_map(Phone::of));
        p
    } else if let Some(p) = ENDINGS.iter().find_map(|&(end, sound)| {
        // A listed word with a common ending: loved, loving, doors.
        let stem = whole.strip_suffix(end).filter(|s| s.len() > 2)?;
        let mut p: Vec<Phone> =
            known(stem).or_else(|| known(&format!("{stem}e")).filter(|_| !end.starts_with('s')))?;
        p.extend(sound.split(' ').filter_map(Phone::of));
        Some(p)
    }) {
        p
    } else {
        by_rule(whole)
    };
    out.dedup_by(|a, b| a == b && !a.vowel());
    out
}

fn hisses(stem: &str) -> bool {
    ["s", "x", "z", "ch", "sh", "ce", "ge", "se"]
        .iter()
        .any(|e| stem.ends_with(e))
}

const ENDINGS: [(&str, &str); 11] = [
    ("s", "z"),
    ("es", "z"),
    ("ed", "d"),
    ("d", "d"),
    ("ing", "ih ng"),
    ("ly", "l iy"),
    ("er", "er"),
    ("est", "ih s t"),
    ("st", "s t"),
    ("eth", "eh th"),
    ("ful", "f uh l"),
];

/// One rule: `letters` between the contexts `left` and `right` sound as `phones`.
struct Rule {
    left: &'static [u8],
    letters: &'static [u8],
    right: &'static [u8],
    phones: Vec<Phone>,
}

static BY_LETTER: LazyLock<Vec<Vec<Rule>>> = LazyLock::new(|| {
    let mut all: Vec<Vec<Rule>> = (0..26).map(|_| Vec::new()).collect();
    for r in RULES.split(['/', '\n']) {
        let Some((pattern, codes)) = r.split_once('=') else {
            continue;
        };
        let (Some((left, rest)), false) = (pattern.split_once('['), r.is_empty()) else {
            continue;
        };
        let Some((letters, right)) = rest.split_once(']') else {
            continue;
        };
        all[usize::from(letters.as_bytes()[0] - b'a')].push(Rule {
            left: left.as_bytes(),
            letters: letters.as_bytes(),
            right: right.as_bytes(),
            phones: codes.split(' ').filter_map(Phone::of).collect(),
        });
    }
    all
});

fn by_rule(word: &str) -> Vec<Phone> {
    let w: Vec<u8> = std::iter::once(b' ')
        .chain(word.bytes().filter(u8::is_ascii_lowercase))
        .chain(*b" ")
        .collect();
    let mut out = Vec::new();
    let mut i = 1;
    while i + 1 < w.len() {
        let rule = BY_LETTER[usize::from(w[i] - b'a')].iter().find(|r| {
            w[i..].starts_with(r.letters)
                && before(&w[..i], r.left)
                && after(&w[i + r.letters.len()..], r.right)
        });
        let Some(r) = rule else {
            i += 1;
            continue;
        };
        out.extend_from_slice(&r.phones);
        i += r.letters.len();
    }
    out
}

fn is_vowel(c: u8) -> bool {
    b"aeiouy".contains(&c)
}

fn is_consonant(c: u8) -> bool {
    c.is_ascii_lowercase() && !is_vowel(c)
}

/// Whether the letters after a match (up to the closing blank) fit a context.
fn after(text: &[u8], context: &[u8]) -> bool {
    let Some((&c, rest)) = context.split_first() else {
        return true;
    };
    let run = |f: fn(u8) -> bool| text.iter().take_while(|&&t| f(t)).count();
    let first = text.first().copied().unwrap_or(b' ');
    match c {
        b'#' => {
            let n = run(is_vowel);
            n > 0 && after(&text[n..], rest)
        }
        b':' => after(&text[run(is_consonant)..], rest),
        b'^' => is_consonant(first) && after(&text[1..], rest),
        b'.' => b"bdvgjlmnrwz".contains(&first) && after(&text[1..], rest),
        b'+' => b"eiy".contains(&first) && after(&text[1..], rest),
        b'%' => ["er ", "e ", "es ", "ed ", "ing ", "ely "]
            .iter()
            .any(|e| text.starts_with(e.as_bytes())),
        _ => first == c && after(text.get(1..).unwrap_or_default(), rest),
    }
}

/// Whether the letters before a match (from the opening blank) fit a context, read from right to left.
fn before(text: &[u8], context: &[u8]) -> bool {
    let Some((&c, rest)) = context.split_last() else {
        return true;
    };
    let run = |f: fn(u8) -> bool| text.iter().rev().take_while(|&&t| f(t)).count();
    let last = text.last().copied().unwrap_or(b' ');
    let cut = |n: usize| &text[..text.len().saturating_sub(n)];
    match c {
        b'#' => {
            let n = run(is_vowel);
            n > 0 && before(cut(n), rest)
        }
        b':' => before(cut(run(is_consonant)), rest),
        b'^' => is_consonant(last) && before(cut(1), rest),
        b'.' => b"bdvgjlmnrwz".contains(&last) && before(cut(1), rest),
        b'+' => b"eiy".contains(&last) && before(cut(1), rest),
        b'&' => {
            if text.ends_with(b"ch") || text.ends_with(b"sh") {
                before(cut(2), rest)
            } else {
                b"scgzxj".contains(&last) && before(cut(1), rest)
            }
        }
        b'@' => {
            if [b"th", b"ch", b"sh"].iter().any(|e| text.ends_with(*e)) {
                before(cut(2), rest)
            } else {
                b"tsrdlznj".contains(&last) && before(cut(1), rest)
            }
        }
        _ => last == c && before(cut(1), rest),
    }
}

/// `left[letters]right=sounds`, the first match wins, blanks count. Contexts: a blank is the edge of the word, `#` one or more
/// vowels, `:` any consonants, `^` one consonant, `.` a voiced consonant, `+` one of e i y, `%` one of the endings
/// er e es ed ing ely, `&` a hiss, `@` a consonant after which a long u loses its y.
#[rustfmt::skip]
const RULES: &str = "
 [a] =ax/ [are] =aa r/ [ar]o=ax r/[ar]#=eh r/ ^[as]#=ey s/[a]wa=ax/[aw]=ao/ :[any]=eh n iy/[a]^+#=ey
#:[ally]=ax l iy/ [al]#=ax l/[again]=ax g eh n/#:[ag]e=ih j/[a]^+:#=ae/ :[a]^+ =ey/[a]^%=ey/ [arr]=ax r
[arr]=ae r/ :[ar] =aa r/[ar] =er/[ar]=aa r/[air]=eh r/[ai]=ey/[ay]=ey/[au]=ao/#:[al] =ax l/#:[als] =ax l z
#:^[ance]=ax n s/#:^[ant]=ax n t/[alk]=ao k/[alm]=aa m/[all]=ao l/[al]^=ao l/ :[able]=ey b ax l/[able]=ax b ax l/[a]st=ae/[ang]+=ey n j
[a]=ae
 [be]^#=b ih/[being]=b iy ih ng/ [bus]#=b ih z/[buil]=b ih l/m[b] =/[b]=b
 [ch]^=k/^e[ch]=k/[ch]=ch/ s[ci]#=s ay/[ci]a=sh/[ci]o=sh/[ci]en=sh/[c]+=s/[ck]=k/[com]%=k ah m/ [com]=k ax m/ [con]^#=k ax n/[c]=k
#:[ded] =d ih d/.e[d] =d/#:^e[d] =t/ [de]^#=d ih/ [dow]=d aw/[du]a=j uw/[dg]=j/[d]=d
#:[e] =/ :[e] =iy/#[ed] =d/#:[e]d =/[ev]er=eh v/[e]^%=iy/[eri]#=iy r iy/[eri]=eh r ih/#:[er]#=er/[er]#=eh r
#:^[er]ed =er/#:^[er]ing=er/[er]=er/ [even]=iy v eh n/#:[e]w=/@[ew]=uw/[ew]=y uw/[e]o=iy/#:&[es] =ih z/#:[e]s =/#:[ely] =l iy/#:^[ence]=ax n s/#:^[ent]=ax n t
#:[ement]=m ax n t/#:[eful]=f uh l/#:[eless]=l eh s/#:[eness]=n eh s/[ee]=iy/[earn]=er n/ [ear]^=er/[ead]=eh d
#:[ea] =iy ax/[ea]su=eh/[ea]=iy/[eigh]=ey/[ei]=iy/ [eye]=ay/[ey]=iy/[eu]=y uw/[e]=eh
[ful]=f uh l/[f]=f
[giv]=g ih v/ [g]i^=g/[ge]t=g eh/su[gges]=g j eh s/[gg]=g/ b#[g]=g/ [gh]=g/ [gn]=n/[g]+=j/#[gh]=/[g]=g
 [hav]=h ae v/ [hour]=aw er/[how]=h aw/[h]#=h/[h]=
 [in]=ih n/ [i] =ay/[in]d=ay n/[ier]=iy er/#:r[ied]=iy d/#:^[ied] =iy d/[ied] =ay d/[ien]=iy eh n/[ie]t=ay eh
#:^[ies] =iy z/[ies] =ay z/ :[i]%=ay/[i]%=iy/[ie]=iy/[i]^+:#=ih/[ir]#=ay r/[iz]%=ay z/[is]%=ay z/[i]d%=ay
+^[i]^+=ih/[i]t%=ay/#:^[i]^+=ih/[i]^+=ay/[ir]=er/[igh]=ay/[ild]=ay l d/[ign] =ay n/[ign]^=ay n/[ign]%=ay n
[ique]=iy k/ #:[ion]=y ax n/[i]a=iy/[i]o=iy/[i]=ih
[j]=j
 [k]n=/[k]=k
[lo]c#=l ow/l[l]=/#:^[le] =ax l/#:^[l]%=ax l/[lead]=l iy d/[l]=l
[mov]=m uw v/#:^[ment]=m ax n t/[m]=m
e[ng]+=n j/[ng]r=ng g/[ng]#=ng g/[ngl]%=ng g ax l/[ng]=ng/[nk]=ng k/m[n] =/[n]=n
[orough]=er ow/#:[or] =er/#:[ors] =er z/[or]=ao r/ [one]=w ah n/[ownd]=aw n d/#[ow] =ow/[own] =ow n/[ow]l=aw
[ow]=ow/ [over]=ow v er/[ov]%=ah v/[o]^%=ow/[o]^en=ow/[o]^i#=ow/[ol]d=ow l/[ought]=ao t/[ough]=ah f/ [ou]=aw
h[ou]s#=aw/[ous]=ax s/[our]=ao r/[ould]=uh d/^[ou]^l=ah/[oup]=uw p/[ou]=aw/[oy]=oy/[oing]=ow ih ng/[oi]=oy
[oor]=ao r/[ook]=uh k/[ood]=uh d/[oo]=uw/[o]e=ow/[o] =ow/[oa]=ow/[on't]=ow n t/c[o]n=aa/[o]ng=ao/ :^[o]n=ah
i[on]=ax n/#:[on] =ax n/#^[on]=ax n/[o]st =ow/[of]^=ao f/[other]=ah dh er/[oss] =ao s/#:^[om]=ax m/[o]=aa
[ph]=f/[peop]=p iy p/[pow]=p aw/ [ps]=s/ [pro]^#=p r ax/[p]=p
[quar]=k w ao r/[que] =k/[qu]=k w/[q]=k
 [re]^#=r iy/ [rh]=r/[r]=r
[sh]=sh/#[sion]=zh ax n/[some]=s ah m/#[sur]#=zh er/[sur]#=sh er/#[su]#=zh uw/#[ssu]#=sh uw/#[sed] =z d/#[s]#=z
[said]=s eh d/^[sion]=sh ax n/[ssion]=sh ax n/[s]s=/.[s] =z/#:.e[s] =z/#:^##[s] =z/#:^#[s] =s/u[s] =s/ :#[s] =z
 [sch]=sh/[s]c+=/#[sm]=z ax m/[stl]=s l/[sten] =s ax n/[s]=s
[ther]=dh er/[tch]=ch/[though]=dh ow/[th]=th/#:[ted] =t ih d/s[ti]#n=ch/[tion]=sh ax n/[ti]o=sh/[ti]a=sh
[tien]=sh ax n/[tur]#=ch er/[ture]=ch er/[tu]a=ch uw/ [tz]=t s/[t]=t
 [un]i=y uw n/ [un]=ah n/@[ur]#=uh r/[ur]#=y uh r/[ur]=er/[u]^ =ah/[u]^^=ah/[uy]=ay/ g[u]#=/g[u]%=/g[u]#=w
#n[u]=y uw/@[u]=uw/[u]=y uw
[view]=v y uw/[v]=v
[wa]s=w aa/[wa]t=w ao/[wa]n=w aa/[whol]=h ow l/[who]=h uw/[wh]=w/[war]%=w eh r/[war]=w ao r/[wor]^=w er/[wr]=r/[w]=w
 [x]=z/[x]=k s
 [y]=y/#:^[y] =iy/#:^[y]i=iy/ :[y] =ay/ :[y]#=ay/ :[y]^+:#=ih/ :[y]^#=ay/[y]=ih
 [zw]=z v/[z]=z";

/// Small words that are hardly ever stressed.
const LIGHT: &str = "a an the of to in on at by for from and or but nor so if as than that is am are was were be been \
has had have it its he him his she her they them their we us our you your my thy me i can could shall should will \
would may might must do does did with into unto it's i'm i'll he's there";

static WORDS: LazyLock<HashMap<&'static str, &'static str>> = LazyLock::new(|| {
    super::words::LISTED
        .split('/')
        .filter_map(|e| e.trim().split_once(' '))
        .collect()
});
