use bevy::prelude::*;
use bevy::render::render_asset::RenderAssetUsages;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use zip::ZipArchive;

#[derive(Resource, Clone)]
pub struct ExtractedZipModel {
    pub fbx_path: Option<PathBuf>,
    pub eye_texture: Option<Handle<Image>>,
    pub body_mesh: Handle<Mesh>,
    pub eye_mesh: Handle<Mesh>,
}

pub fn base_dir() -> PathBuf {
    if cfg!(target_os = "android") {
        PathBuf::from("/data/data/com.example.rustengine/files")
    } else {
        PathBuf::from(".")
    }
}

fn unpack_zip_archive(
    zip_path: &Path,
    out_dir: &Path,
) -> io::Result<(Option<PathBuf>, Option<PathBuf>)> {
    let file = File::open(zip_path)?;
    let mut archive = ZipArchive::new(file)?;
    fs::create_dir_all(out_dir)?;

    let mut fbx_out = None;
    let mut eye_out = None;

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        if entry.is_dir() {
            continue;
        }
        let Some(rel_path) = entry.enclosed_name() else {
            continue;
        };
        let dest = out_dir.join(rel_path);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut out_file = File::create(&dest)?;
        io::copy(&mut entry, &mut out_file)?;

        let lower = dest.to_string_lossy().to_ascii_lowercase();
        if lower.ends_with(".fbx") {
            fbx_out = Some(dest);
        } else if lower.contains("blackeye") || lower.ends_with(".jpg") || lower.ends_with(".png") {
            eye_out = Some(dest);
        }
    }

    Ok((fbx_out, eye_out))
}

pub fn load_zip_model(
    asset_server: &AssetServer,
    meshes: &mut Assets<Mesh>,
    images: &mut Assets<Image>,
) -> ExtractedZipModel {
    let candidates = [
        PathBuf::from("../src/assets/male-character-grey-man.zip"),
        PathBuf::from("src/assets/male-character-grey-man.zip"),
        base_dir().join("src/assets/male-character-grey-man.zip"),
        base_dir().join("male-character-grey-man.zip"),
    ];

    let zip_file = candidates.into_iter().find(|p| p.exists());
    let mut fbx_path = None;
    let mut eye_texture = None;

    if let Some(zp) = zip_file {
        let out_dir = base_dir().join("extracted_grey_man");
        match unpack_zip_archive(&zp, &out_dir) {
            Ok((fbx, eye)) => {
                fbx_path = fbx;
                if let Some(ep) = eye {
                    if let Ok(bytes) = fs::read(&ep) {
                        if let Ok(img) = Image::from_buffer(
                            &bytes,
                            bevy::image::ImageType::Extension("jpg"),
                            bevy::image::CompressedImageFormats::NONE,
                            true,
                            bevy::image::ImageSampler::Default,
                            RenderAssetUsages::default(),
                        ) {
                            eye_texture = Some(images.add(img));
                        }
                    }
                    if eye_texture.is_none() {
                        if let Ok(rel) = ep
                            .strip_prefix("src/assets")
                            .or_else(|_| ep.strip_prefix("../src/assets"))
                        {
                            eye_texture =
                                Some(asset_server.load(rel.to_string_lossy().to_string()));
                        }
                    }
                }
                if let Some(ref fp) = fbx_path {
                    if let Ok(mut f) = File::open(fp) {
                        let mut buf = [0u8; 64];
                        let _ = f.read(&mut buf);
                    }
                }
                info!(
                    "Unpacked male-character-grey-man.zip -> {}",
                    out_dir.display()
                );
            }
            Err(e) => warn!("Failed to unpack male-character-grey-man.zip: {e}"),
        }
    } else {
        warn!("male-character-grey-man.zip not found in src/assets");
    }

    ExtractedZipModel {
        fbx_path,
        eye_texture,
        body_mesh: meshes.add(Cuboid::new(0.65, 1.5, 0.35)),
        eye_mesh: meshes.add(Cuboid::new(0.14, 0.14, 0.05)),
    }
}
