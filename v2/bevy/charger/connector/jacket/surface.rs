//! The same two small, repeating swatches serve every model. Pigment and
//! surface finish remain separate so a metal ferrule, a soft overmould and
//! a woven suspension cord can share one draw.
use super::*;
use bevy::{
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

const SIZE: usize = 256;
pub(super) const POLYMER: [f32; 2] = [0.813, 0.5];
pub(super) const METAL: [f32; 2] = [0.938, 0.5];

// Channels are linear. An explicit mip chain stops the fine crosshatch
// sparkling against dark pavement as the camera moves away.
fn tile(data: Vec<u8>) -> Image {
    let mut image = Image::new(
        Extent3d {
            width: SIZE as u32,
            height: SIZE as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    let bytes = image.data.as_mut().unwrap();
    let mut offset = 0;
    let mut width = SIZE;
    while width > 1 {
        let next = bytes.len();
        for y in (0..width).step_by(2) {
            for x in (0..width).step_by(2) {
                let start = offset + 4 * (y * width + x);
                for c in 0..4 {
                    let at = start + c;
                    let sum = u16::from(bytes[at])
                        + u16::from(bytes[at + 4])
                        + u16::from(bytes[at + width * 4])
                        + u16::from(bytes[at + width * 4 + 4]);
                    bytes.push(((sum + 2) / 4) as u8);
                }
            }
        }
        offset = next;
        width /= 2;
        image.texture_descriptor.mip_level_count += 1;
    }
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::Repeat,
        anisotropy_clamp: 4,
        ..ImageSamplerDescriptor::linear()
    });
    image
}

fn swatch(u: f32, v: f32) -> (f32, f32, f32) {
    // U 0..1/2: carbon jacket. Shallow longitudinal tooling marks in
    // the elastomer reveal the weave underneath the polished surface.
    // U 1/2..3/4: the much more exposed counterbalance braid.
    if u < 0.75 {
        let rope = u >= 0.5;
        let t = if rope { 4. * (u - 0.5) } else { 2. * u };
        let w = if rope { 7. } else { 17. };
        let h = if rope { 13. } else { 26. };
        let a = TAU * (w * t + h * v);
        let b = TAU * (w * t - h * v);
        let over = if (0.5 * a).sin() * (0.5 * b).sin() < 0. {
            a
        } else {
            b
        };
        let grain = 0.5 + 0.5 * over.cos();
        let tow = (0.91 + 0.09 * (over * 3.).cos()) * grain;
        if rope {
            return (0.29 + 0.71 * tow, 0.59 - 0.22 * tow, 0.);
        }
        let rib = (TAU * 33. * t).cos().max(0.).powi(4);
        let face = (t * 3.).fract();
        // A woven witness mark along the coloured tracer on each third
        // of the circumference. No baked highlights or world-space UVs.
        let marker = if (0.04..0.125).contains(&face) && (0.12..0.34).contains(&v) {
            if (v * 26. + face * 5.).fract() < 0.46 {
                0.58
            } else {
                0.98
            }
        } else {
            1.
        };
        return (
            (0.72 + 0.23 * tow + 0.05 * rib) * marker,
            0.484 - 0.104 * tow - 0.053 * rib,
            0.03,
        );
    }
    if u < 0.875 {
        (1., 0.435, 0.)
    } else {
        (1., 0.277, 0.68)
    }
}

pub(crate) fn jacket_material(images: &mut Assets<Image>) -> StandardMaterial {
    let mut pigment = Vec::with_capacity(SIZE * SIZE * 16 / 3);
    let mut finish = Vec::with_capacity(pigment.capacity());
    for y in 0..SIZE {
        for x in 0..SIZE {
            let (light, rough, metal) = swatch(
                (x as f32 + 0.5) / SIZE as f32,
                (y as f32 + 0.5) / SIZE as f32,
            );
            let value = (light * 255.).round() as u8;
            pigment.extend([value, value, value, 255]);
            finish.extend([
                255,
                (rough * 255.).round() as u8,
                (metal * 255.).round() as u8,
                255,
            ]);
        }
    }
    StandardMaterial {
        base_color_texture: Some(images.add(tile(pigment))),
        metallic_roughness_texture: Some(images.add(tile(finish))),
        perceptual_roughness: 1.,
        metallic: 1.,
        reflectance: 0.373,
        ..default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lead_material_has_full_filtered_repeat_chain() {
        let mut images = Assets::default();
        let mat = jacket_material(&mut images);
        for handle in [
            mat.base_color_texture.unwrap(),
            mat.metallic_roughness_texture.unwrap(),
        ] {
            let image = images.get(&handle).unwrap();
            assert_eq!(image.texture_descriptor.mip_level_count, 9);
            assert_eq!(
                image.data.as_ref().unwrap().len(),
                (SIZE * SIZE * 4 - 1) * 4 / 3
            );
        }
    }
}
