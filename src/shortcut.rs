use std::{
    fs, io,
    path::{Path, PathBuf},
};
use windows::{
    Win32::{
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
            CoTaskMemFree, CoUninitialize, IPersistFile,
        },
        UI::Shell::{
            FOLDERID_Programs, IShellLinkW, KF_FLAG_CREATE, SHGetKnownFolderPath, ShellLink,
        },
    },
    core::{HSTRING, Interface},
};

// A single 64x64 BGRA icon using the same artwork as the main window.
fn icon_data() -> Vec<u8> {
    let mut data = vec![0, 0, 1, 0, 1, 0, 64, 64, 0, 0, 1, 0, 32, 0];
    for n in [
        40u32 + 64 * 64 * 4 + 512,
        22,
        40,
        64,
        128,
        0x00200001,
        0,
        64 * 64 * 4,
        0,
        0,
        0,
        0,
    ] {
        data.extend(n.to_le_bytes());
    }
    for row in crate::icon().rgba.as_chunks::<256>().0.iter().rev() {
        for pixel in row.as_chunks::<4>().0 {
            data.extend([pixel[2], pixel[1], pixel[0], pixel[3]]);
        }
    }
    data.extend([0; 512]);
    data
}

fn write_link(exe: &Path, icon: &Path) -> windows::core::Result<()> {
    // This function runs on its own STA thread. Release the allocated known-folder
    // path and COM objects before the thread uninitializes its apartment.
    unsafe {
        let raw = SHGetKnownFolderPath(&FOLDERID_Programs, KF_FLAG_CREATE, None)?;
        let programs = raw.to_string();
        CoTaskMemFree(Some(raw.0.cast()));
        let file = PathBuf::from(programs?).join("Relay Media.lnk");
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(exe))?;
        link.SetWorkingDirectory(&HSTRING::from(exe.parent().unwrap()))?;
        link.SetIconLocation(&HSTRING::from(icon), 0)?;
        link.SetDescription(&HSTRING::from("Relay Media downloader and converter"))?;
        link.cast::<IPersistFile>()?
            .Save(&HSTRING::from(file.as_path()), true)?;
    }
    Ok(())
}

pub fn register() -> io::Result<()> {
    let exe = std::env::current_exe()?;
    let dir = dirs::data_local_dir()
        .ok_or_else(|| io::Error::other("No local app directory"))?
        .join("RelayMedia");
    fs::create_dir_all(&dir)?;
    let icon = dir.join("relay.ico");
    let bytes = icon_data();
    if fs::read(&icon).ok().as_ref() != Some(&bytes) {
        fs::write(&icon, bytes)?;
    }
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    }
    let result = write_link(&exe, &icon);
    unsafe {
        CoUninitialize();
    }
    result.map_err(io::Error::other)
}
