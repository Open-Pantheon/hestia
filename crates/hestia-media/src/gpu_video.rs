//! Android hardware picture ownership.

use std::os::fd::OwnedFd;
use std::sync::Arc;

use ndk::media::image_reader::{Image, ImageReader};

use crate::Colorimetry;

// Renderer availability is shared with the desktop's GPU path.
pub use crate::native_picture::{GpuOutput, GpuRendererStatus};

/// An image reader shared by the codec and the pictures acquired from it:
/// the reader is deleted only after its last picture.
pub(crate) struct SharedReader(pub(crate) ImageReader);

// SAFETY: an AImageReader may be used from any thread one call at a time;
// only the decoder thread acquires from it, and the last reference (on any
// thread) deletes it.
unsafe impl Send for SharedReader {}
unsafe impl Sync for SharedReader {}

/// One decoded picture, in a GPU buffer.
pub struct GpuPicture {
    // Declared first: dropped (AImage_delete) before the reader.
    image: Image,
    _reader: Arc<SharedReader>,
    /// The visible picture's size.
    pub width: u32,
    pub height: u32,
    /// Where it lies in the buffer, in texture coordinates: x, y, width,
    /// height (the buffer can be taller, e.g. 1088 rows for 1080).
    pub crop: [f32; 4],
}

// SAFETY: an AImage may be used and deleted from any thread.
unsafe impl Send for GpuPicture {}

impl GpuPicture {
    pub(crate) fn new(image: Image, reader: Arc<SharedReader>) -> Result<Self, String> {
        let buffer = image.hardware_buffer().map_err(|e| format!("hardware buffer: {e:?}"))?;
        let desc = buffer.describe();
        let (buffer_w, buffer_h) = (desc.width.max(1) as i32, desc.height.max(1) as i32);
        let (left, top, right, bottom) = match image.crop_rect() {
            Ok(r) if r.right > r.left && r.bottom > r.top => (
                r.left.max(0),
                r.top.max(0),
                r.right.min(buffer_w),
                r.bottom.min(buffer_h),
            ),
            _ => (0, 0, buffer_w, buffer_h),
        };
        let (bw, bh) = (buffer_w as f32, buffer_h as f32);
        Ok(Self {
            image,
            _reader: reader,
            width: (right - left).max(1) as u32,
            height: (bottom - top).max(1) as u32,
            crop: [
                left as f32 / bw,
                top as f32 / bh,
                (right - left) as f32 / bw,
                (bottom - top) as f32 / bh,
            ],
        })
    }

    /// The picture's `AHardwareBuffer *`, valid while `self` lives.
    pub fn hardware_buffer(&self) -> *mut std::ffi::c_void {
        self.image
            .hardware_buffer()
            .map_or(std::ptr::null_mut(), |b| b.as_ptr().cast())
    }

    /// Which reader the picture's buffer belongs to: one value per stream,
    /// because a stream's pictures all come from one `ImageReader`. A renderer
    /// that keeps something per buffer keys it on this and the buffer address,
    /// since a freed buffer's address is handed to the next stream's buffers.
    pub fn reader_id(&self) -> usize {
        Arc::as_ptr(&self._reader) as usize
    }

    /// The fence protects the decoder from reusing the image before the GPU
    /// finishes sampling it. The reader stays live through the release call.
    pub fn release(self, fence: OwnedFd) {
        self.image.delete_async(fence);
    }
}

/// Where an image reader's planes lie in memory, read once so the copy and
/// the upload can both trust them.
#[derive(Clone, Copy, Debug)]
pub struct PlaneLayout {
    /// The visible picture: the crop's size, counted from the top left
    /// because a decoder pads the bottom and the right instead.
    pub width: usize,
    pub height: usize,
    /// Bytes per row, and per sample, for planes 0, 1 and 2.
    pub row_stride: [usize; 3],
    pub pixel_stride: [usize; 3],
    /// Whether both chroma samples of a pixel sit next to each other in one
    /// plane; [`Self::chroma_interleaved`] says why.
    interleaved: bool,
    /// Whether the renderer may sample these planes where they lie, which is
    /// stricter than copying them; [`Self::can_borrow`] explains.
    borrowable: bool,
}

/// Whether a plane of `bytes` bytes holds `width` by `height` samples with
/// these strides: its last sample is inside what the reader reports.
fn reaches(bytes: usize, row: usize, pixel: usize, width: usize, height: usize) -> bool {
    width > 0 && height > 0 && bytes > (height - 1) * row + (width - 1) * pixel
}

impl PlaneLayout {
    /// The layout of an image's three planes, or `None` when they are not the
    /// shape even a copy of them needs: a zero stride, luma samples wider than
    /// a byte, rows narrower than the picture, or a plane that stops before
    /// the sample its own size implies. [`Self::can_borrow`] says whether they
    /// are also the shape the renderer uploads straight from them.
    pub(crate) fn read(image: &Image, fallback: (i32, i32)) -> Option<Self> {
        let (width, height) = match image.crop_rect() {
            Ok(r) if r.right > r.left && r.bottom > r.top => (r.right - r.left, r.bottom - r.top),
            _ => fallback,
        };
        let (width, height) = (width.max(1) as usize, height.max(1) as usize);
        let (mut row_stride, mut pixel_stride, mut bytes) = ([0; 3], [0; 3], [0; 3]);
        for plane in 0..3usize {
            row_stride[plane] = image.plane_row_stride(plane as i32).ok()? as usize;
            pixel_stride[plane] = image.plane_pixel_stride(plane as i32).ok()? as usize;
            bytes[plane] = image.plane_data(plane as i32).ok()?.len();
        }
        if row_stride.contains(&0) || pixel_stride.contains(&0) || pixel_stride[0] != 1 {
            return None;
        }
        let (cw, ch) = (width.div_ceil(2), height.div_ceil(2));
        if row_stride[0] < width || row_stride[1] < cw || row_stride[2] < cw {
            return None;
        }
        let fits = |plane: usize| {
            let (w, h) = if plane == 0 { (width, height) } else { (cw, ch) };
            reaches(bytes[plane], row_stride[plane], pixel_stride[plane], w, h)
        };
        if !(fits(0) && fits(1) && fits(2)) {
            return None;
        }
        // Interleaved chroma is one plane only if the red sample really is
        // the byte after the blue one. A reader that reports a pixel stride of
        // 2 but keeps the samples apart is a shape no shader can sample, so
        // the picture is copied instead.
        let interleaved = pixel_stride[1] == 2
            && pixel_stride[2] == 2
            && match (image.plane_data(1), image.plane_data(2)) {
                (Ok(u), Ok(v)) => (v.as_ptr() as usize) == (u.as_ptr() as usize) + 1,
                _ => false,
            };
        // The renderer uploading an interleaved picture is stricter than
        // copying it: a row has to hold a whole number of pairs, and the last
        // pair of the last row has to be inside what the two chroma planes
        // cover together. A reader counts the red byte of that pair as part of
        // plane 2, which leaves plane 1 a byte short of a pair the shader still
        // reads from, so plane 1's length on its own proves too little.
        let borrowable = !interleaved
            || (row_stride[1] % 2 == 0
                && row_stride[1] / 2 >= cw
                && bytes[1].max(bytes[2] + 1) >= (ch - 1) * row_stride[1] + cw * 2);
        Some(Self {
            width,
            height,
            row_stride,
            pixel_stride,
            interleaved,
            borrowable,
        })
    }

    /// Whether the renderer may sample these planes where they lie instead of
    /// being handed a copy: every sample the shader reaches is inside what the
    /// reader reported. Copying is possible for more shapes than uploading, so
    /// a `false` here costs one copy per picture, not the GPU colour path.
    pub fn can_borrow(&self) -> bool {
        self.borrowable
    }

    /// Whether one plane holds both chroma samples of a pixel, next to each
    /// other (what a hardware decoder writes, and what the reader then
    /// reports as a pixel stride of 2).
    pub fn chroma_interleaved(&self) -> bool {
        self.interleaved
    }
}

/// One decoded picture the renderer uploads where the codec wrote it: the
/// planes of an image reader, without a copy into the decoder's own buffer.
pub struct ReaderPicture {
    // Declared first: dropped (AImage_delete) before the reader.
    image: Image,
    _reader: Arc<SharedReader>,
    layout: PlaneLayout,
    pub colorimetry: Colorimetry,
}

// SAFETY: an AImage may be used and deleted from any thread; only the
// decoder thread acquires from the reader, and the last reference deletes it.
unsafe impl Send for ReaderPicture {}

impl ReaderPicture {
    pub(crate) fn new(image: Image, reader: Arc<SharedReader>, colorimetry: Colorimetry, layout: PlaneLayout) -> Self {
        Self {
            image,
            _reader: reader,
            layout,
            colorimetry,
        }
    }

    pub fn width(&self) -> u32 {
        self.layout.width as u32
    }

    pub fn height(&self) -> u32 {
        self.layout.height as u32
    }

    pub fn layout(&self) -> PlaneLayout {
        self.layout
    }

    /// A plane's bytes, its bytes per row and its bytes per sample. They
    /// belong to the reader's buffer: valid while this picture lives, and
    /// while anything reading them (a GL driver running an upload it was
    /// handed) is done.
    pub fn plane(&self, plane: usize) -> Result<(&[u8], usize, usize), String> {
        let data = self
            .image
            .plane_data(plane as i32)
            .map_err(|e| format!("image reader plane {plane}: {e:?}"))?;
        Ok((data, self.layout.row_stride[plane], self.layout.pixel_stride[plane]))
    }
}
