use super::*;
use crate::app::Image;

/// Keep the composer one row tall even for several screenshots.
pub(super) fn draft_images(s: &State, t: Theme, draft: &crate::app::Draft) -> El {
    let mut strip = row()
        .key("draft-images")
        .w_full()
        .h(84.)
        .gap(8.)
        .center_y()
        .scroll_x();
    for (n, image) in draft.images.iter().enumerate() {
        let uri = image.uri();
        let mut preview = t
            .control("Preview image")
            .key(format!("preview-image-{n}"))
            .size(112., 76.)
            .fill(t.bg)
            .border(1., t.line)
            .help(format!("Open image · {} × {}", image.width, image.height));
        if let Some(thumb) = s.thumbnails.get(&uri)
            && thumb.intrinsic_size().is_some()
        {
            preview = preview.pixels_fit(thumb.pixels(), rune::SurfaceFit::Fit);
        } else {
            preview = preview.child(glyph(&IMAGE, 20., t.muted));
        }
        strip = strip.child(
            el().size(112., 76.)
                .child(
                    preview
                        .on_press(move |s: &mut State| s.action(Action::PreviewImage(uri.clone()))),
                )
                .child(
                    t.tool(&X, "Remove image", Action::RemoveImage(n))
                        .key(format!("remove-image-{n}"))
                        .absolute(84., 4.)
                        .size(24., 24.)
                        .radius(12.)
                        .fill(t.field)
                        .border(1., t.line),
                ),
        );
    }
    if draft.pending_pastes > 0 {
        strip = strip.child(
            row()
                .key("pending-image")
                .center_y()
                .gap(8.)
                .child(glyph(&IMAGE, 17., t.muted))
                .child(line("Preparing image…", 13., 400., t.muted)),
        );
    }
    strip
}

/// Keep a place for the picture while the backend checks disk and Graph.
/// The image cache wakes Rune when decoding finishes.
pub(super) fn inline_image(
    s: &State,
    t: Theme,
    src: &str,
    alt: Option<&str>,
    width: Option<f32>,
    height: Option<f32>,
) -> El {
    let state = s.app.media.get(src);
    let size = width
        .zip(height)
        .filter(|(w, h)| w.is_finite() && h.is_finite() && *w > 0. && *h > 0.);
    let frame = |(w, h): (f32, f32), ratio: f32| {
        el().max_w(w.clamp(80., 440.))
            .max_h(h.clamp(56., 280.))
            .aspect_fit(ratio.clamp(0.35, 6.))
            .radius(9.)
    };
    let loading = || {
        let (w, h) = size.unwrap_or((320., 180.));
        frame((w, h), w / h)
            .fill(t.field)
            .border(1., t.line)
            .center()
            .label("Loading image")
            .child(glyph(&IMAGE, 22., t.muted))
    };
    if matches!(state, Some(Image::Loading)) {
        return loading();
    }
    if let Some(Image::Ready(uri)) = state
        && let Some((_, img)) = s.ctx.images.borrow().iter().find(|(k, _)| k == uri)
    {
        if img.error().is_some() {
            return notice(t, "Image unavailable");
        }
        if let Some([w, h]) = img.intrinsic_size() {
            let uri = uri.clone();
            return frame(size.unwrap_or((w, h)), w / h)
                .pixels_fit(img.pixels(), rune::SurfaceFit::Fit)
                .role("button")
                .focusable(true)
                .label(alt.filter(|a| !a.is_empty()).unwrap_or("Preview image"))
                .help("Open image preview")
                .on_press(move |s: &mut State| s.action(Action::PreviewImage(uri.clone())));
        }
        return loading();
    }
    if !crate::graph::is_hosted_image(src) {
        return notice(
            t,
            if src.starts_with("bytes:") {
                "Image unavailable"
            } else {
                "External image blocked"
            },
        );
    } else if s.app.demo || !s.app.is_signed_in_here() {
        return notice(t, "Image unavailable");
    } else if matches!(state, Some(Image::Missing)) {
        let url = src.to_owned();
        return notice(t, "Image unavailable")
            .role("button")
            .label("Retry image")
            .focusable(true)
            .hover_fill(t.hover)
            .child(glyph(&REFRESH_CW, 14., t.accent))
            .child(line("Retry", 12., 500., t.accent))
            .on_press(move |s: &mut State| s.action(Action::LoadMedia(url.clone())));
    }
    let account = s.app.active;
    let url = src.to_owned();
    loading().on_visible(move |s: &mut State, visible, _| {
        if visible
            && s.app.active == account
            && !matches!(s.app.media.get(&url), Some(Image::Missing))
        {
            s.app.apply(Action::LoadMedia(url.clone()), &s.ctx);
        }
    })
}

fn notice(t: Theme, message: &str) -> El {
    row()
        .w_full()
        .max_w(300.)
        .h(38.)
        .px(10.)
        .center_y()
        .gap(8.)
        .fill(t.field)
        .border(1., t.line)
        .radius(8.)
        .child(glyph(&IMAGE, 16., t.muted))
        .child(line(message, 12., 400., t.muted).w(0.).grow(1.))
}

fn file_type(name: &str) -> String {
    let Some((stem, ext)) = name.rsplit_once('.') else {
        return "File".into();
    };
    if stem.is_empty()
        || !(1..=8).contains(&ext.len())
        || !ext.bytes().all(|b| b.is_ascii_alphanumeric())
    {
        return "File".into();
    }
    let ext = ext.to_ascii_uppercase();
    let kind = match ext.as_str() {
        "ZIP" | "RAR" | "TAR" | "GZ" | "7Z" => "archive",
        "PDF" | "DOC" | "DOCX" | "ODT" | "RTF" => "document",
        "PPT" | "PPTX" | "ODP" => "presentation",
        "XLS" | "XLSX" | "ODS" | "CSV" => "spreadsheet",
        "PNG" | "JPG" | "JPEG" | "WEBP" | "GIF" | "HEIC" => "image",
        _ => "file",
    };
    format!("{ext} {kind}")
}

pub(super) fn file_card(t: Theme, file: &Attachment, delivery: Delivery) -> Option<El> {
    let url = file
        .url
        .as_ref()
        .filter(|url| url.starts_with("https://") || url.starts_with("http://"));
    if !matches!(file.kind, AttachmentKind::File) && url.is_none() {
        return None;
    }
    let name = file
        .name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or("Attachment");
    let mut detail = file_type(name);
    if url.is_none() && delivery == Delivery::Sent {
        detail.push_str(" · Link unavailable");
    }
    let mut card = row()
        .w_full()
        .max_w(344.)
        .h(60.)
        .px(12.)
        .gap(11.)
        .center_y()
        .fill(t.field)
        .border(1., t.line)
        .radius(10.)
        .child(
            el().size(36., 36.)
                .radius(8.)
                .fill(t.accent.alpha(0.13))
                .center()
                .child(glyph(&FILE_TEXT, 21., t.accent)),
        )
        .child(
            col()
                .w(0.)
                .grow(1.)
                .gap(3.)
                .child(line(name, 14., 500., t.fg))
                .child(line(detail, 12., 400., t.muted)),
        );
    if let Some(url) = url {
        let url = url.clone();
        card = card
            .role("button")
            .label(format!("Open {name}"))
            .focusable(true)
            .help(format!("Open {name} in browser"))
            .hover_fill(t.active)
            .child(glyph(&EXTERNAL_LINK, 16., t.muted))
            .on_press(move |s: &mut State| s.action(Action::OpenUrl(url.clone())));
    }
    Some(card)
}
