//! Windows 构建期为 `portable-launcher` 嵌入应用图标（256×256 PNG-in-ICO）与 PerMonitorV2/asInvoker 清单，不依赖第三方 crate 或外部 rc.exe。
use std::{env, fs, path::PathBuf};

const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const RT_MANIFEST: u16 = 24;

fn manifest_xml() -> String {
    let version = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "1.0.0".into());
    let quad = version.split(['-', '+']).next().unwrap_or("1.0.0");
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity version="{quad}.0" processorArchitecture="amd64" name="io.github.ChasYuan.animewallpaper.portable" type="win32"/>
  <description>animewallpapers Windows Portable Launcher</description>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}}"/>
    </application>
  </compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    </windowsSettings>
  </application>
</assembly>
"#
    )
}

fn push_resource(out: &mut Vec<u8>, type_id: u16, name_id: u16, data: &[u8]) {
    let data_size = u32::try_from(data.len()).expect("resource too large");
    out.extend_from_slice(&data_size.to_le_bytes());
    out.extend_from_slice(&32u32.to_le_bytes()); // HeaderSize for numeric Type + numeric Name
    out.extend_from_slice(&0xFFFFu16.to_le_bytes());
    out.extend_from_slice(&type_id.to_le_bytes());
    out.extend_from_slice(&0xFFFFu16.to_le_bytes());
    out.extend_from_slice(&name_id.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // DataVersion
    out.extend_from_slice(&0x0030u16.to_le_bytes()); // MemoryFlags (MOVEABLE | PURE)
    out.extend_from_slice(&0x0409u16.to_le_bytes()); // LanguageId (en-US)
    out.extend_from_slice(&0u32.to_le_bytes()); // Version
    out.extend_from_slice(&0u32.to_le_bytes()); // Characteristics
    out.extend_from_slice(data);
    while !out.len().is_multiple_of(4) {
        out.push(0);
    }
}

fn build_res(png: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(png.len() + 2048);
    // 32 字节 Win32 .res 规范空头（区分 32-bit RES 格式）。
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&32u32.to_le_bytes());
    out.extend_from_slice(&0xFFFFu16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0xFFFFu16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());

    push_resource(&mut out, RT_ICON, 1, png);

    let mut group = Vec::with_capacity(20);
    group.extend_from_slice(&0u16.to_le_bytes()); // idReserved
    group.extend_from_slice(&1u16.to_le_bytes()); // idType = ICON
    group.extend_from_slice(&1u16.to_le_bytes()); // idCount = 1
    group.push(0); // bWidth = 256
    group.push(0); // bHeight = 256
    group.push(0); // bColorCount
    group.push(0); // bReserved
    group.extend_from_slice(&1u16.to_le_bytes()); // wPlanes
    group.extend_from_slice(&32u16.to_le_bytes()); // wBitCount
    group.extend_from_slice(&(u32::try_from(png.len()).expect("icon too large")).to_le_bytes());
    group.extend_from_slice(&1u16.to_le_bytes()); // nId -> RT_ICON #1
    push_resource(&mut out, RT_GROUP_ICON, 1, &group);

    let manifest = manifest_xml();
    push_resource(&mut out, RT_MANIFEST, 1, manifest.as_bytes());
    out
}

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=icons/128x128@2x.png");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let png = fs::read(manifest_dir.join("icons/128x128@2x.png")).expect("read app icon png");
    assert!(
        png.starts_with(b"\x89PNG\r\n\x1a\n"),
        "expected PNG icon for Windows portable launcher"
    );
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let res_path = out_dir.join("portable-launcher.res");
    fs::write(&res_path, build_res(&png)).expect("write portable-launcher.res");
    println!(
        "cargo::rustc-link-arg-bin=portable-launcher={}",
        res_path.display()
    );
}
