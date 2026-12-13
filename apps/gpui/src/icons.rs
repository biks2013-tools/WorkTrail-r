//! The icons of the application: Lucide's, as the kit bundles them. A few beyond the kit's default set are added here
//! (`ExtraIcons`), and the program's assets are the kit's and these together (`AppAssets`).

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, Sizable as _};
use gpui_kit::*;
use std::borrow::Cow;

gpui_kit::assets::icon_assets!(
    pub ExtraIcons,
    [CircleCheck, CircleDashed, TriangleAlert, Eye, EyeOff, Mail, Paperclip, Clock, Trash, MessageSquare, Briefcase, Tag, Archive, Pencil, Send, Hand, Pin, Link, StickyNote, FileSpreadsheet, Presentation, FolderPlus, ClipboardPaste, ChevronsDownUp, FilePlus, Sparkles, SquarePen, RotateCcw, Activity, FileImage, MessageSquareText, Layers]
);

/// The kit's assets and the extra icons.
pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some(bytes) = ExtraIcons.load(path)? {
            return Ok(Some(bytes));
        }
        gpui_kit::assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths = gpui_kit::assets::Assets.list(path)?;
        paths.extend(ExtraIcons.list(path)?);
        paths.sort();
        paths.dedup();
        Ok(paths)
    }
}

/// A small icon, in the text's colour.
pub fn icon(name: IconName) -> Icon {
    Icon::new(name).small()
}

/// The icon of a file by its kind.
pub fn of_file(name: &str) -> IconName {
    let kind = name.rsplit_once('.').map(|(_, kind)| kind.to_lowercase()).unwrap_or_default();
    match kind.as_str() {
        "xlsx" | "xls" | "csv" | "numbers" | "ods" => IconName::FileSpreadsheet,
        "pptx" | "ppt" | "key" | "odp" => IconName::Presentation,
        "eml" | "msg" => IconName::Mail,
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "heic" | "tiff" | "bmp" | "svg" => IconName::FileImage,
        _ => IconName::FileText,
    }
}

/// The icon of a button made by a helper, by its id; none for a button that is a word only.
pub fn for_button(id: &str) -> Option<IconName> {
    Some(match id {
        "doc-open" | "email-outlook" => IconName::ExternalLink,
        "doc-finder" | "email-finder" => IconName::FolderOpen,
        "doc-rename" => IconName::Pencil,
        "doc-trash" | "email-trash" => IconName::Trash,
        "doc-source" => IconName::Link,
        "email-note-edit" => IconName::StickyNote,
        "email-hide" => IconName::EyeOff,
        "emails-add" => IconName::Mail,
        "emails-new-folder" => IconName::FolderPlus,
        "emails-expand" => IconName::ChevronsUpDown,
        "emails-collapse" => IconName::ChevronsDownUp,
        "emails-clean" | "email-clean" => IconName::Sparkles,
        "email-restore" => IconName::RotateCcw,
        "changes-prev" => IconName::ChevronLeft,
        "changes-next" => IconName::ChevronRight,
        _ => return None,
    })
}
