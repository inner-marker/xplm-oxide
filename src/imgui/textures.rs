//! Textures for the Dear `ImGui` integration.
//!
//! Dear `ImGui` 1.92 asks the renderer to create, update and destroy its textures (the font atlas
//! and any images). X-Plane's `XPLMCreateTexture` only takes complete RGBA8 images and can't update
//! part of a texture, so the store keeps a CPU copy of every texture. An update patches the copy,
//! and the X-Plane texture is re-created from it before the next draw (the SDK says creating and
//! destroying textures every frame is safe).
//!
//! Everything except [`TextureStore::upload_dirty`] is pure Rust, so it is unit-tested without
//! X-Plane.

use std::collections::HashMap;

use crate::wrappers::xplmwrap_panel_graphics::{Texture, TextureError};

/// The pixel formats Dear `ImGui` hands to a renderer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PixelFormat {
    /// 4 bytes per pixel: R, G, B, A.
    Rgba8,
    /// 1 byte per pixel: alpha only. Stored as white with that alpha.
    Alpha8,
}

impl PixelFormat {
    const fn bytes_per_pixel(self) -> usize {
        match self {
            Self::Rgba8 => 4,
            Self::Alpha8 => 1,
        }
    }
}

/// The rectangle of a texture an update replaces, in pixels from the top-left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct UpdateRect {
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
}

/// Why a texture request couldn't be applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TextureStoreError {
    /// A size or offset overflowed `usize` (or the texture ID counter ran out).
    SizeOverflow,
    /// The source's bytes per row are fewer than one tightly packed row needs.
    RowPitchTooSmall { row_pitch: usize, needed: usize },
    /// The source data is shorter than its size and row pitch say.
    SourceTooShort,
    /// An update rectangle reaches outside the texture.
    RectOutOfBounds,
    /// No texture with this ID is stored.
    UnknownTexture(u64),
    /// X-Plane refused the upload.
    Upload(TextureError),
}

impl core::fmt::Display for TextureStoreError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::SizeOverflow => f.write_str("texture size overflowed"),
            Self::RowPitchTooSmall { row_pitch, needed } => {
                write!(
                    f,
                    "texture row pitch {row_pitch} is smaller than a row ({needed} bytes)"
                )
            }
            Self::SourceTooShort => f.write_str("texture data is shorter than its size says"),
            Self::RectOutOfBounds => f.write_str("texture update reaches outside the texture"),
            Self::UnknownTexture(id) => write!(f, "no texture with ID {id}"),
            Self::Upload(err) => write!(f, "texture upload failed: {err}"),
        }
    }
}

impl std::error::Error for TextureStoreError {}

/// Append `source` (one row in `format`) to `out` as RGBA8. Alpha8 becomes white with that alpha.
fn push_rgba(out: &mut Vec<u8>, format: PixelFormat, source: &[u8]) {
    match format {
        PixelFormat::Rgba8 => out.extend_from_slice(source),
        PixelFormat::Alpha8 => {
            for &alpha in source {
                out.extend_from_slice(&[255, 255, 255, alpha]);
            }
        }
    }
}

/// The source bytes of row `row`: `tight` bytes starting `row * row_pitch` bytes in.
fn source_row(
    source: &[u8],
    row: usize,
    row_pitch: usize,
    tight: usize,
) -> Result<&[u8], TextureStoreError> {
    let start = row
        .checked_mul(row_pitch)
        .ok_or(TextureStoreError::SizeOverflow)?;
    let end = start
        .checked_add(tight)
        .ok_or(TextureStoreError::SizeOverflow)?;
    source
        .get(start..end)
        .ok_or(TextureStoreError::SourceTooShort)
}

/// Convert a whole `width` × `height` image with `row_pitch` bytes per source row into tight
/// RGBA8 rows.
fn to_rgba8(
    format: PixelFormat,
    width: u32,
    height: u32,
    row_pitch: usize,
    source: &[u8],
) -> Result<Vec<u8>, TextureStoreError> {
    let width = usize::try_from(width).map_err(|_| TextureStoreError::SizeOverflow)?;
    let height = usize::try_from(height).map_err(|_| TextureStoreError::SizeOverflow)?;
    let tight = width
        .checked_mul(format.bytes_per_pixel())
        .ok_or(TextureStoreError::SizeOverflow)?;
    if row_pitch < tight {
        return Err(TextureStoreError::RowPitchTooSmall {
            row_pitch,
            needed: tight,
        });
    }
    let len = width
        .checked_mul(height)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or(TextureStoreError::SizeOverflow)?;

    let mut rgba = Vec::with_capacity(len);
    for row in 0..height {
        push_rgba(
            &mut rgba,
            format,
            source_row(source, row, row_pitch, tight)?,
        );
    }
    Ok(rgba)
}

/// A stored texture: its CPU copy as tight RGBA8 rows, and its X-Plane texture once uploaded.
#[derive(Debug)]
struct StoredTexture {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
    /// `None` until uploaded, and again after each update.
    uploaded: Option<Texture>,
}

impl StoredTexture {
    /// Replace `rect` with `source` (`row_pitch` bytes per row, in `format`).
    fn patch(
        &mut self,
        format: PixelFormat,
        rect: UpdateRect,
        row_pitch: usize,
        source: &[u8],
    ) -> Result<(), TextureStoreError> {
        let overflow = TextureStoreError::SizeOverflow;
        let (x, y) = (usize::from(rect.x), usize::from(rect.y));
        let (width, height) = (usize::from(rect.width), usize::from(rect.height));
        let texture_width = usize::try_from(self.width).map_err(|_| overflow.clone())?;
        let texture_height = usize::try_from(self.height).map_err(|_| overflow.clone())?;
        if x.checked_add(width)
            .is_none_or(|right| right > texture_width)
            || y.checked_add(height)
                .is_none_or(|bottom| bottom > texture_height)
        {
            return Err(TextureStoreError::RectOutOfBounds);
        }

        let tight = width
            .checked_mul(format.bytes_per_pixel())
            .ok_or(overflow.clone())?;
        if row_pitch < tight {
            return Err(TextureStoreError::RowPitchTooSmall {
                row_pitch,
                needed: tight,
            });
        }
        let texture_row = texture_width.checked_mul(4).ok_or(overflow.clone())?;
        let rect_row = width.checked_mul(4).ok_or(overflow.clone())?;

        let mut converted = Vec::with_capacity(rect_row);
        for row in 0..height {
            converted.clear();
            push_rgba(
                &mut converted,
                format,
                source_row(source, row, row_pitch, tight)?,
            );
            let start = y
                .checked_add(row)
                .and_then(|texture_y| texture_y.checked_mul(texture_row))
                .and_then(|offset| x.checked_mul(4).and_then(|left| offset.checked_add(left)))
                .ok_or(overflow.clone())?;
            let end = start.checked_add(rect_row).ok_or(overflow.clone())?;
            self.rgba
                .get_mut(start..end)
                .ok_or(TextureStoreError::RectOutOfBounds)?
                .copy_from_slice(&converted);
        }
        Ok(())
    }
}

/// Dear `ImGui`'s textures, keyed by the ID the store hands back to `ImGui`.
#[derive(Debug)]
pub(crate) struct TextureStore {
    textures: HashMap<u64, StoredTexture>,
    next_id: u64,
}

impl TextureStore {
    pub(crate) fn new() -> Self {
        // ID 0 is left unused, so it can never be mistaken for "no texture".
        Self {
            textures: HashMap::new(),
            next_id: 1,
        }
    }

    /// Store a new texture from `source` and return its ID. It's uploaded by the next
    /// [`upload_dirty`](Self::upload_dirty).
    pub(crate) fn create(
        &mut self,
        format: PixelFormat,
        width: u32,
        height: u32,
        row_pitch: usize,
        source: &[u8],
    ) -> Result<u64, TextureStoreError> {
        let rgba = to_rgba8(format, width, height, row_pitch, source)?;
        let id = self.next_id;
        self.next_id = id.checked_add(1).ok_or(TextureStoreError::SizeOverflow)?;
        let _ = self.textures.insert(
            id,
            StoredTexture {
                width,
                height,
                rgba,
                uploaded: None,
            },
        );
        Ok(id)
    }

    /// Patch `rect` of texture `id` with `source`. It's re-uploaded by the next
    /// [`upload_dirty`](Self::upload_dirty).
    pub(crate) fn update(
        &mut self,
        id: u64,
        format: PixelFormat,
        rect: UpdateRect,
        row_pitch: usize,
        source: &[u8],
    ) -> Result<(), TextureStoreError> {
        let texture = self
            .textures
            .get_mut(&id)
            .ok_or(TextureStoreError::UnknownTexture(id))?;
        texture.patch(format, rect, row_pitch, source)?;
        texture.uploaded = None;
        Ok(())
    }

    /// Remove texture `id`, destroying its X-Plane texture. Returns whether it existed.
    pub(crate) fn destroy(&mut self, id: u64) -> bool {
        self.textures.remove(&id).is_some()
    }

    /// Remove every texture.
    pub(crate) fn clear(&mut self) {
        self.textures.clear();
    }

    /// Whether texture `id` is stored.
    #[cfg(test)]
    pub(crate) fn contains(&self, id: u64) -> bool {
        self.textures.contains_key(&id)
    }

    /// The CPU copy of texture `id` as tight RGBA8 rows.
    #[cfg(test)]
    pub(crate) fn rgba(&self, id: u64) -> Option<&[u8]> {
        self.textures
            .get(&id)
            .map(|texture| texture.rgba.as_slice())
    }

    /// The uploaded X-Plane texture for `id`, if it is up to date.
    pub(crate) fn texture(&self, id: u64) -> Option<&Texture> {
        self.textures
            .get(&id)
            .and_then(|texture| texture.uploaded.as_ref())
    }

    /// Upload every new or updated texture to X-Plane. Main thread only (it calls
    /// `XPLMCreateTexture`).
    pub(crate) fn upload_dirty(&mut self) -> Result<(), TextureStoreError> {
        for texture in self
            .textures
            .values_mut()
            .filter(|texture| texture.uploaded.is_none())
        {
            let uploaded = Texture::from_rgba(&texture.rgba, texture.width, texture.height)
                .map_err(TextureStoreError::Upload)?;
            texture.uploaded = Some(uploaded);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: [u8; 4] = [255, 0, 0, 255];
    const BLUE: [u8; 4] = [0, 0, 255, 255];

    #[test]
    fn rgba_rows_are_copied_tight() {
        // 2×2 RGBA with 2 bytes of padding per row.
        let source = [RED, BLUE]
            .concat()
            .into_iter()
            .chain([9, 9])
            .chain([BLUE, RED].concat())
            .chain([9, 9])
            .collect::<Vec<_>>();
        let rgba = to_rgba8(PixelFormat::Rgba8, 2, 2, 10, &source).unwrap();
        assert_eq!(rgba, [RED, BLUE, BLUE, RED].concat());
    }

    #[test]
    fn alpha8_becomes_white_with_alpha() {
        let rgba = to_rgba8(PixelFormat::Alpha8, 2, 1, 2, &[0, 128]).unwrap();
        assert_eq!(rgba, [255, 255, 255, 0, 255, 255, 255, 128]);
    }

    #[test]
    fn bad_sources_are_refused() {
        assert_eq!(
            to_rgba8(PixelFormat::Rgba8, 2, 1, 7, &[0; 8]),
            Err(TextureStoreError::RowPitchTooSmall {
                row_pitch: 7,
                needed: 8
            })
        );
        assert_eq!(
            to_rgba8(PixelFormat::Rgba8, 2, 2, 8, &[0; 12]),
            Err(TextureStoreError::SourceTooShort)
        );
    }

    #[test]
    fn updates_patch_the_cpu_copy() {
        let mut store = TextureStore::new();
        let id = store
            .create(PixelFormat::Rgba8, 2, 2, 8, &[RED; 4].concat())
            .unwrap();
        assert_eq!(id, 1);

        // Replace the bottom-right pixel with blue, from an Alpha8-free RGBA source.
        store
            .update(
                id,
                PixelFormat::Rgba8,
                UpdateRect {
                    x: 1,
                    y: 1,
                    width: 1,
                    height: 1,
                },
                4,
                &BLUE,
            )
            .unwrap();
        assert_eq!(
            store.rgba(id).unwrap(),
            [RED, RED, RED, BLUE].concat().as_slice()
        );

        // An Alpha8 update to the top row.
        store
            .update(
                id,
                PixelFormat::Alpha8,
                UpdateRect {
                    x: 0,
                    y: 0,
                    width: 2,
                    height: 1,
                },
                2,
                &[10, 20],
            )
            .unwrap();
        assert_eq!(
            &store.rgba(id).unwrap()[..8],
            &[255, 255, 255, 10, 255, 255, 255, 20]
        );
    }

    #[test]
    fn bad_updates_are_refused() {
        let mut store = TextureStore::new();
        let id = store
            .create(PixelFormat::Rgba8, 2, 2, 8, &[RED; 4].concat())
            .unwrap();
        let outside = UpdateRect {
            x: 1,
            y: 0,
            width: 2,
            height: 1,
        };
        assert_eq!(
            store.update(id, PixelFormat::Rgba8, outside, 8, &[0; 8]),
            Err(TextureStoreError::RectOutOfBounds)
        );
        let one = UpdateRect {
            x: 0,
            y: 0,
            width: 1,
            height: 1,
        };
        assert_eq!(
            store.update(id, PixelFormat::Rgba8, one, 3, &[0; 4]),
            Err(TextureStoreError::RowPitchTooSmall {
                row_pitch: 3,
                needed: 4
            })
        );
        assert_eq!(
            store.update(99, PixelFormat::Rgba8, one, 4, &RED),
            Err(TextureStoreError::UnknownTexture(99))
        );
    }

    #[test]
    fn destroy_removes_textures() {
        let mut store = TextureStore::new();
        let first = store.create(PixelFormat::Alpha8, 1, 1, 1, &[255]).unwrap();
        let second = store.create(PixelFormat::Alpha8, 1, 1, 1, &[255]).unwrap();
        assert_ne!(first, second);
        assert!(store.destroy(first));
        assert!(!store.destroy(first));
        assert!(!store.contains(first) && store.contains(second));
        assert!(
            store.texture(second).is_none(),
            "nothing is uploaded until upload_dirty"
        );
        store.clear();
        assert!(!store.contains(second));
    }
}
