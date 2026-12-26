//! A top-level folder's own icon (`_root`'s `icon`, synced with the rest): an emoji, or one of
//! [`GLYPHS`] with or without one of [`COLORS`] (`cloud:pink`). None: the folder's glyph.

use super::*;

/// The icons a folder can have besides an emoji, by their file in `assets/icons/`.
pub const GLYPHS: [&str; 11] = ["collection", "folder", "cloud", "palette", "cap", "bag", "server", "star", "globe", "board", "code"];
/// Their colours, in the order of the interface's chips (`design::chip::ALL`).
pub const COLORS: [&str; 9] = ["blue", "lime", "yellow", "orange", "rose", "pink", "purple", "cyan", "sky"];

/// `icon` as a glyph and its colour's place in [`COLORS`]; None: not one of [`GLYPHS`] (an emoji).
pub fn glyph_of(icon: &str) -> Option<(&'static str, Option<usize>)> {
    let (name, color) = icon.split_once(':').map_or((icon, None), |(n, c)| (n, Some(c)));
    Some((GLYPHS.into_iter().find(|g| *g == name)?, color.and_then(|c| COLORS.iter().position(|x| *x == c))))
}

impl Store {
    /// The top-level folder's icon. A name this build doesn't have (a newer one's) is none.
    pub fn top_icon(&self) -> Option<String> {
        if !self.v5 { return None }
        let icon = self.merged.borrow().get(meta::FOLDER_ITEM, "icon")?.as_str()?.to_string();
        (glyph_of(&icon).is_some() || !icon.is_empty() && icon.len() <= 64 && !icon.chars().any(|c| c.is_ascii_alphabetic() || c.is_control())).then_some(icon)
    }

    pub fn set_top_icon(&mut self, icon: Option<&str>) -> Result<()> {
        anyhow::ensure!(self.v5, "这个文件夹的格式太旧，不能设置图标");
        let _lock = self.begin_write()?;
        self.ensure_open_folder(None)?;
        if self.top_icon().as_deref() == icon { return Ok(()) }
        meta::commit_over(&self.top_dir, &self.me, &self.clock, &mut self.merged.borrow_mut(), vec![(meta::FOLDER_ITEM.to_string(), "icon".to_string(), icon.map_or(serde_json::Value::Null, Into::into))], &mut self.warnings)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folders_icon_is_kept_and_a_locked_folder_keeps_its_own() {
        let root = crate::vfs::TestDir::new("fdl-top-icon");
        crate::vfs::create_dir_all(&root).unwrap();
        let mut s = Store::open_top_folder(&root).unwrap();
        assert_eq!(s.top_icon(), None);
        s.set_top_icon(Some("🧑‍⚕️")).unwrap();
        assert_eq!(Store::open_top_folder(&root).unwrap().top_icon().as_deref(), Some("🧑‍⚕️"), "on disk, for every device");
        s.set_top_icon(Some("cloud:pink")).unwrap();
        s.set_top_locked(true).unwrap();
        assert!(s.set_top_icon(None).unwrap_err().downcast_ref::<Locked>().is_some());
        s.set_top_locked(false).unwrap();
        assert_eq!(s.top_icon().as_deref(), Some("cloud:pink"));
        s.set_top_icon(Some("rocket:pink")).unwrap();
        assert_eq!(s.top_icon(), None, "a newer build's glyph isn't drawn as text");
        s.set_top_icon(None).unwrap();
        assert_eq!(s.top_icon(), None);
        assert_eq!((glyph_of("cloud:pink"), glyph_of("cap"), glyph_of("🔥")), (Some(("cloud", Some(5))), Some(("cap", None)), None));
    }
}
