//! Penyamaran nama. Model hanya melihat kode seperti P-014, nama asli dipasang kembali di Host.

use store::{people, Db};

#[derive(Debug, Clone, Default)]
pub struct Masker {
    /// Nama lengkap lebih dulu, lalu nama depan yang tidak dipakai dua orang.
    names: Vec<(String, String)>,
    full: Vec<(String, String)>,
}

fn is_word(c: Option<char>) -> bool {
    c.is_some_and(char::is_alphanumeric)
}

/// Mengganti kata utuh tanpa membedakan huruf besar dan kecil.
fn replace_word(text: &str, word: &str, with: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let target: Vec<char> = word.to_lowercase().chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let end = i + target.len();
        let hit = !target.is_empty()
            && end <= chars.len()
            && chars[i..end].iter().zip(&target).all(|(a, b)| a.to_lowercase().eq(b.to_lowercase()))
            && !is_word(i.checked_sub(1).map(|p| chars[p]))
            && !is_word(chars.get(end).copied());
        if hit {
            out.push_str(with);
            i = end;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

impl Masker {
    pub fn new(people: impl IntoIterator<Item = (String, String)>) -> Self {
        let full: Vec<(String, String)> = people.into_iter().collect();
        let first = |n: &str| n.split_whitespace().next().unwrap_or(n).to_lowercase();
        let mut names: Vec<_> = full.iter().map(|(id, n)| (n.clone(), id.clone())).collect();
        for (id, n) in &full {
            let f = first(n);
            if full.iter().filter(|(_, other)| first(other) == f).count() == 1 {
                names.push((f, id.clone()));
            }
        }
        names.sort_by_key(|(n, _)| std::cmp::Reverse(n.len()));
        Self { names, full }
    }

    pub async fn load(db: &Db) -> store::Result<Self> {
        Ok(Self::new(people::all(db).await?.into_iter().map(|e| (e.id, e.name))))
    }

    pub fn mask(&self, text: &str) -> String {
        self.names.iter().fold(text.to_owned(), |t, (name, id)| replace_word(&t, name, id))
    }

    pub fn unmask(&self, text: &str) -> String {
        self.full.iter().fold(text.to_owned(), |t, (id, name)| replace_word(&t, id, name))
    }

    pub fn name(&self, id: &str) -> String {
        self.full.iter().find(|(i, _)| i == id).map_or_else(|| id.to_owned(), |(_, n)| n.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn masker() -> Masker {
        Masker::new(
            [("P-001", "Sari Wulandari"), ("P-002", "Eka Nugroho"), ("P-003", "Sari Dewi")].map(|(a, b)| (a.into(), b.into())),
        )
    }

    #[test]
    fn hides_and_restores_names() {
        let m = masker();
        assert_eq!(
            m.mask("Kenapa KPI eka turun? Bandingkan dengan Eka Nugroho."),
            "Kenapa KPI P-002 turun? Bandingkan dengan P-002."
        );
        assert_eq!(m.unmask("P-002 lembur 16 jam."), "Eka Nugroho lembur 16 jam.");
    }

    #[test]
    fn leaves_other_words_alone() {
        let m = masker();
        assert_eq!(m.mask("seka ekabel Merdeka"), "seka ekabel Merdeka");
        assert_eq!(m.mask("Sari hadir"), "Sari hadir", "nama depan ganda tidak boleh ditebak");
        assert_eq!(m.mask("sari dewi hadir"), "P-003 hadir");
        assert_eq!(m.unmask("P-0021"), "P-0021");
    }
}
