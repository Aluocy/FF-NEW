use crate::Result;

#[tauri::command]
pub async fn quote_clipboard_image(window: tauri::WebviewWindow) -> Result<tauri::ipc::Response> {
    if window.label() != "main" && !super::LABELS.contains(&window.label()) {
        return Err("未知编辑窗口".into());
    }
    crate::blocking(|| Ok(tauri::ipc::Response::new(read_image().unwrap_or_default()))).await
}

#[cfg(not(windows))]
fn read_image() -> Option<Vec<u8>> {
    None
}

#[cfg(windows)]
fn read_image() -> Option<Vec<u8>> {
    use windows_sys::Win32::System::{
        DataExchange::{CloseClipboard, GetClipboardData, GetClipboardSequenceNumber, OpenClipboard, RegisterClipboardFormatA},
        Memory::{GlobalLock, GlobalSize, GlobalUnlock},
    };
    struct Clipboard;
    impl Drop for Clipboard {
        fn drop(&mut self) {
            unsafe {
                CloseClipboard();
            }
        }
    }
    // Windows owns each clipboard handle. Copy bounded bytes before unlocking it.
    let sequence = unsafe { GetClipboardSequenceNumber() };
    let _guard = (0..4).find_map(|attempt| {
        if attempt > 0 {
            std::thread::sleep(std::time::Duration::from_millis(12));
        }
        if sequence != 0 && unsafe { GetClipboardSequenceNumber() } != sequence {
            return None;
        }
        (unsafe { OpenClipboard(std::ptr::null_mut()) } != 0).then(|| Clipboard)
    })?;
    fn data(format: u32) -> Option<Vec<u8>> {
        if format == 0 {
            return None;
        }
        let h = unsafe { GetClipboardData(format) };
        if h.is_null() {
            return None;
        }
        let len = unsafe { GlobalSize(h) };
        if !(8..=25_000_000).contains(&len) {
            return None;
        }
        let ptr = unsafe { GlobalLock(h) };
        if ptr.is_null() {
            return None;
        }
        let out = unsafe { std::slice::from_raw_parts(ptr.cast::<u8>(), len) }.to_vec();
        unsafe {
            GlobalUnlock(h);
        }
        Some(out)
    }
    let png = unsafe { RegisterClipboardFormatA(c"PNG".as_ptr().cast()) };
    if let Some(image) = data(png).filter(|b| b.starts_with(&[137, 80, 78, 71, 13, 10, 26, 10])) {
        return Some(image);
    }
    // Windows can expose an Office bitmap as CF_DIBV5, CF_DIB, or both.
    [17, 8].into_iter().find_map(|format| data(format).and_then(|dib| dib_to_bmp(&dib)))
}

#[cfg(any(windows, test))]
fn dib_to_bmp(dib: &[u8]) -> Option<Vec<u8>> {
    let u32_at = |i: usize| {
        dib.get(i..i + 4)
            .and_then(|x| x.try_into().ok())
            .map(u32::from_le_bytes)
    };
    let header = u32_at(0)?;
    let width = u32_at(4)? as i32;
    let height = (u32_at(8)? as i32).unsigned_abs();
    if !matches!(header, 40 | 52 | 56 | 108 | 124)
        || header as usize > dib.len()
        || !(1..=12_000).contains(&width)
        || !(1..=12_000).contains(&height)
    {
        return None;
    }
    let bits = u16::from_le_bytes(dib.get(14..16)?.try_into().ok()?);
    if dib.get(12..14)? != [1, 0] || !matches!(bits, 1 | 4 | 8 | 16 | 24 | 32) {
        return None;
    }
    let compression = u32_at(16)?;
    if !matches!(compression, 0 | 3 | 6) || (compression != 0 && !matches!(bits, 16 | 32)) {
        return None;
    }
    let used = u32_at(32)?;
    if used > 256 {
        return None;
    }
    let colors = if used > 0 {
        used
    } else if bits <= 8 {
        1 << bits
    } else {
        0
    };
    let masks = if header == 40 && compression != 0 {
        if compression == 6 { 16 } else { 12 }
    } else {
        0
    };
    let pixel_offset = header + 4 * colors + masks;
    let stride = (width as u32 * u32::from(bits)).div_ceil(32) * 4;
    if (pixel_offset + stride * height) as usize > dib.len() {
        return None;
    }
    let mut bmp = Vec::with_capacity(dib.len() + 14);
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&((dib.len() + 14) as u32).to_le_bytes());
    bmp.extend_from_slice(&[0; 4]);
    bmp.extend_from_slice(&(14 + pixel_offset).to_le_bytes());
    bmp.extend_from_slice(dib);
    Some(bmp)
}

#[cfg(test)]
mod tests {
    use super::dib_to_bmp;

    #[test]
    fn accepts_padded_dib_and_v5_and_rejects_truncated_bitmap() {
        for (header, height) in [(40usize, 2i32), (124, -2)] {
            // Two 24-bit pixels require a padded 8-byte row.
            let mut dib = vec![0u8; header + 16];
            dib[0..4].copy_from_slice(&(header as u32).to_le_bytes());
            dib[4..8].copy_from_slice(&2u32.to_le_bytes());
            dib[8..12].copy_from_slice(&height.to_le_bytes());
            dib[12..16].copy_from_slice(&[1, 0, 24, 0]);
            dib[header] = 32;
            let bmp = dib_to_bmp(&dib).unwrap();
            assert_eq!(&bmp[..2], b"BM");
            assert_eq!(u32::from_le_bytes(bmp[10..14].try_into().unwrap()), 14 + header as u32);
            assert_eq!(&bmp[14 + header..], &dib[header..]);
            assert!(dib_to_bmp(&dib[..dib.len() - 1]).is_none());
        }
    }
}
