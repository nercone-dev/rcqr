use rcqr::RCQRPalette;

use crate::Status;

/// `rcqr_palette`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct Palette {
    front: [u8; 3],
    background: [u8; 3],
    layers: [[u8; 3]; 3],
}

impl From<RCQRPalette> for Palette {
    fn from(palette: RCQRPalette) -> Palette {
        Palette {
            front: palette.front(),
            background: palette.background(),
            layers: palette.layers(),
        }
    }
}

impl TryFrom<Palette> for RCQRPalette {
    type Error = Status;

    fn try_from(palette: Palette) -> Result<RCQRPalette, Status> {
        Ok(RCQRPalette::new(
            palette.front,
            palette.background,
            palette.layers,
        )?)
    }
}

/// # Safety
///
/// `out` is NULL or valid for writing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcqr_palette_preset(preset: u32, out: *mut Palette) -> Status {
    Status::of(|| {
        let palette = match preset {
            0 => RCQRPalette::DARK,
            1 => RCQRPalette::LIGHT,
            2 => RCQRPalette::VIVID,
            _ => return Err(Status::InvalidArgument),
        };
        if out.is_null() {
            return Err(Status::InvalidArgument);
        }
        // SAFETY: it is not NULL, so valid. What is there may not be initialized.
        unsafe { out.write(palette.into()) };
        Ok(())
    })
}

/// # Safety
///
/// `palette` is NULL or valid for reading, `compatible` NULL or valid for writing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcqr_palette_check(
    palette: *const Palette,
    compatible: *mut bool,
) -> Status {
    Status::of(|| {
        // SAFETY: as the caller promises.
        let palette = unsafe { palette.as_ref() }.ok_or(Status::InvalidArgument)?;
        if compatible.is_null() {
            return Err(Status::InvalidArgument);
        }
        let palette = RCQRPalette::try_from(*palette)?;
        // SAFETY: it is not NULL, so valid. What is there may not be initialized.
        unsafe { compatible.write(palette.compatible()) };
        Ok(())
    })
}
