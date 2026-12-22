//! Forgiving text matching for pickers: "mail" finds Email, "insta" finds Instagram, "discrod" finds Discord.

/// Drops accents from common Latin letters, so "lopez" matches "López". Expects lowercase.
fn plain(c: char) -> char {
    match c {
        'à'..='å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'č' | 'ĉ' | 'ċ' => 'c',
        'ď' | 'đ' | 'ð' => 'd',
        'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
        'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => 'i',
        'ķ' => 'k',
        'ĺ' | 'ļ' | 'ľ' | 'ł' => 'l',
        'ñ' | 'ń' | 'ņ' | 'ň' => 'n',
        'ò'..='ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => 'o',
        'ŕ' | 'ř' => 'r',
        'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => 's',
        'ţ' | 'ť' | 'ț' => 't',
        'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
        'ý' | 'ÿ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        c => c,
    }
}

/// Lowercase letters and digits only, without accents.
pub fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).map(plain).collect()
}

fn subsequence_gaps(q: &[char], t: &[char]) -> Option<usize> {
    let (mut ti, mut gaps, mut started) = (0, 0, false);
    for &c in q {
        loop {
            let tc = *t.get(ti)?;
            ti += 1;
            if tc == c {
                started = true;
                break;
            }
            if started {
                gaps += 1;
            }
        }
    }
    Some(gaps)
}

/// Edit distance where swapping two neighbouring letters counts as one typo.
fn edit_distance(a: &[char], b: &[char]) -> usize {
    let (n, m) = (a.len(), b.len());
    let mut d = vec![vec![0usize; m + 1]; n + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, cell) in d[0].iter_mut().enumerate() {
        *cell = j;
    }
    for i in 1..=n {
        for j in 1..=m {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            d[i][j] = (d[i - 1][j] + 1).min(d[i][j - 1] + 1).min(d[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                d[i][j] = d[i][j].min(d[i - 2][j - 2] + 1);
            }
        }
    }
    d[n][m]
}

/// How many typos apart two words are.
pub fn typos(a: &str, b: &str) -> usize {
    edit_distance(&a.chars().collect::<Vec<_>>(), &b.chars().collect::<Vec<_>>())
}

/// How well `query` matches `text`; higher is better, `None` is no match. An empty query matches everything.
pub fn score(query: &str, text: &str) -> Option<i32> {
    let q = norm(query);
    if q.is_empty() {
        return Some(0);
    }
    let t = norm(text);
    let words: Vec<String> = text.split(|c: char| !c.is_alphanumeric()).map(norm).filter(|w| !w.is_empty()).collect();
    let len_penalty = t.len().min(40) as i32;
    if t == q {
        return Some(1000);
    }
    if t.starts_with(&q) {
        return Some(900 - len_penalty);
    }
    if words.iter().any(|w| w.starts_with(&q)) {
        return Some(800 - len_penalty);
    }
    if let Some(pos) = t.find(&q) {
        return Some(700 - pos.min(50) as i32 - len_penalty);
    }
    let qc: Vec<char> = q.chars().collect();
    let tc: Vec<char> = t.chars().collect();
    if qc.len() >= 2 {
        if let Some(gaps) = subsequence_gaps(&qc, &tc) {
            if gaps <= qc.len() * 2 {
                return Some(500 - (gaps as i32) * 10 - len_penalty);
            }
        }
    }
    // Typos: compare against the start of the text and each word.
    if qc.len() >= 3 {
        let allowed = if qc.len() >= 6 { 2 } else { 1 };
        let candidates = std::iter::once(t.clone()).chain(words);
        let best = candidates
            .map(|w| {
                let wc: Vec<char> = w.chars().collect();
                let cut = &wc[..wc.len().min(qc.len())];
                edit_distance(&qc, cut).min(edit_distance(&qc, &wc))
            })
            .min()?;
        if best <= allowed {
            return Some(300 - best as i32 * 50 - len_penalty);
        }
    }
    None
}

/// Best score of a name and its other names.
pub fn score_any<'a>(query: &str, names: impl IntoIterator<Item = &'a str>) -> Option<i32> {
    let mut names = names.into_iter();
    let first = names.next().map(|n| score(query, n)).unwrap_or(None);
    // Other names rank a little below the main one.
    names.filter_map(|n| score(query, n).map(|s| s - 5)).chain(first).max()
}

/// Sorts `items` by how well they match, dropping those that don't. Ties keep their order.
pub fn rank<T>(query: &str, items: Vec<T>, names: impl Fn(&T) -> Vec<&str>) -> Vec<T> {
    let mut scored: Vec<(i32, usize, T)> = items
        .into_iter()
        .enumerate()
        .filter_map(|(i, it)| score_any(query, names(&it)).map(|s| (s, i, it)))
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    scored.into_iter().map(|(_, _, it)| it).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_words_match() {
        assert!(score("mail", "Email").is_some());
        assert!(score("insta", "Instagram").is_some());
        assert!(score("", "anything").is_some());
        assert!(score("zzz", "Email").is_none());
    }

    #[test]
    fn better_matches_rank_higher() {
        let s = |q, t| score(q, t).unwrap();
        assert!(s("email", "Email") > s("email", "Login email"));
        assert!(s("ph", "Phone") > s("ph", "Graph"));
        assert!(s("past", "Past location") > s("pslc", "Past location"));
    }

    #[test]
    fn small_typos_are_forgiven() {
        assert!(score("discrod", "Discord").is_some());
        assert!(score("robox", "Roblox").is_some());
        assert!(score("emial", "Email").is_some());
        assert!(score("cat", "Discord").is_none());
    }

    #[test]
    fn rank_orders_and_filters() {
        let items = vec!["Phone", "Email", "Phone model", "Location"];
        let out = rank("phone", items, |s| vec![*s]);
        assert_eq!(out, ["Phone", "Phone model"]);
        let out = rank("mail", vec!["Phone", "Email"], |s| vec![*s]);
        assert_eq!(out, ["Email"]);
    }
}
