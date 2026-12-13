//! Downsample single-level textures once as they load. An operator's fur
//! and the fine grain of a distant street tree need the same filtering.
use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy::{prelude::*, render::render_resource::TextureFormat};

#[derive(Copy, Clone)]
pub(super) enum Map {
    Pigment,
    Normal,
    Roughness,
}

impl Map {
    // Approximate the sRGB transfer by a square for these pale tint maps.
    // Green in glTF's ORM texture is the square root of linear roughness.
    fn rms(self, channel: usize) -> bool {
        match self {
            Self::Pigment => channel < 3,
            Self::Roughness => channel == 1,
            Self::Normal => false,
        }
    }
}

pub(super) fn pyramid(image: &mut Image, role: Map) {
    let mut size = image.width() as usize;
    if image.texture_descriptor.mip_level_count != 1
        || image.height() as usize != size
        || !(size.is_power_of_two() || (size.is_multiple_of(3) && (size / 3).is_power_of_two()))
        || !matches!(
            image.texture_descriptor.format,
            TextureFormat::Rgba8UnormSrgb | TextureFormat::Rgba8Unorm
        )
    {
        return;
    }
    let Some(data) = image.data.as_mut().filter(|d| d.len() == 4 * size * size) else {
        return;
    };
    data.reserve(data.len() / 3);
    let mut src = 0;
    while size > 1 {
        let dst = data.len();
        // The 768 and 1536 pixel portrait maps have one odd level.
        // Average the whole 3 x 3 rather than dropping the last column.
        let step = if size == 3 { 3 } else { 2 };
        for y in (0..size).step_by(step) {
            for x in (0..size).step_by(step) {
                let first = src + (size * y + x) * 4;
                for ch in 0..4 {
                    if size == 3 {
                        let samples = (0..9).map(|i| data[first + 4 * i + ch] as u32);
                        let value = if role.rms(ch) {
                            (samples.map(|v| v * v).sum::<u32>() as f32 / 9.)
                                .sqrt()
                                .round() as u8
                        } else {
                            ((samples.sum::<u32>() + 4) / 9) as u8
                        };
                        data.push(value);
                        continue;
                    }
                    let pixels =
                        [0, 4, 4 * size, 4 * size + 4].map(|i| data[first + ch + i] as u32);
                    let value = if role.rms(ch) {
                        let squares = pixels.into_iter().map(|v| v * v).sum::<u32>();
                        (squares as f32 * 0.25).sqrt().round() as u8
                    } else {
                        ((pixels.iter().sum::<u32>() + 2) / 4) as u8
                    };
                    data.push(value);
                }
            }
        }
        size /= 2;
        src = dst;
        image.texture_descriptor.mip_level_count += 1;
    }
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        anisotropy_clamp: 4,
        ..ImageSamplerDescriptor::linear()
    });
}

pub(super) fn surface_maps(
    server: Res<AssetServer>,
    mut events: MessageReader<AssetEvent<Image>>,
    mut images: ResMut<Assets<Image>>,
) {
    for event in events.read() {
        let AssetEvent::LoadedWithDependencies { id } = *event else {
            continue;
        };
        let Some(path) = server.get_path(id) else {
            continue;
        };
        let file = path.path();
        if !file.extension().is_some_and(|ext| ext == "jpg")
            || !(file.starts_with("v2/art/botany")
                || file.starts_with("v2/art/operators")
                    && file
                        .file_name()
                        .is_some_and(|f| f.to_string_lossy().starts_with("duck-"))
                || file.starts_with("v2/art/charger")
                    && file
                        .file_name()
                        .is_some_and(|f| f.to_string_lossy().starts_with("panel-")))
        {
            continue;
        }
        let role = if file.to_string_lossy().ends_with("-normal.jpg") {
            Map::Normal
        } else if file.to_string_lossy().ends_with("-rm.jpg") {
            Map::Roughness
        } else {
            Map::Pigment
        };
        if let Some(mut image) = images.get_mut(id) {
            pyramid(&mut image, role);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use bevy::{
        asset::RenderAssetUsages,
        render::render_resource::{Extent3d, TextureDimension},
    };

    #[test]
    fn portrait_includes_the_last_row_and_column_in_its_final_mip() {
        let mut pixels = vec![0u8; 36];
        pixels[32..].fill(252);
        let mut img = Image::new(
            Extent3d {
                width: 3,
                height: 3,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            pixels,
            TextureFormat::Rgba8Unorm,
            RenderAssetUsages::default(),
        );
        pyramid(&mut img, Map::Pigment);
        assert_eq!(&img.data.unwrap()[36..], &[84, 84, 84, 28]);
    }

    #[test]
    fn filtered_surface_keeps_the_original_and_one_complete_mip_chain() {
        let top = [0, 0, 0, 255, 255, 255, 255, 255].repeat(8);
        for (role, expected) in [
            (Map::Pigment, [180, 180, 180, 255]),
            (Map::Normal, [128, 128, 128, 255]),
            (Map::Roughness, [128, 180, 128, 255]),
        ] {
            let mut image = Image::new(
                Extent3d {
                    width: 4,
                    height: 4,
                    depth_or_array_layers: 1,
                },
                TextureDimension::D2,
                top.clone(),
                TextureFormat::Rgba8Unorm,
                RenderAssetUsages::default(),
            );
            pyramid(&mut image, role);
            pyramid(&mut image, role);
            assert_eq!(image.texture_descriptor.mip_level_count, 3);
            let pixels = image.data.unwrap();
            assert_eq!(pixels[..64], top);
            assert_eq!(pixels[64..], expected.repeat(5));
        }
    }
}
