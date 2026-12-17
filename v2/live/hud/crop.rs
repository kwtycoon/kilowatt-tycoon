//! ImageNode::rect is measured in pixels of the *loaded* texture. Browser
//! previews and full-resolution photographs share composition, not dimensions.
use bevy::prelude::*;

#[derive(Component)]
pub(crate) struct PhotoCrop {
    aspect: f32,
    center_x: f32,
}

impl PhotoCrop {
    pub(crate) fn new(aspect: f32, center_x: f32) -> Self {
        Self { aspect, center_x }
    }

    fn bounds(&self, image: Vec2) -> Rect {
        let width = image.x.min(image.y * self.aspect);
        let height = image.y.min(image.x / self.aspect);
        let x = (self.center_x * image.x - width * 0.5).clamp(0., image.x - width);
        let y = (image.y - height) * 0.5;
        Rect::new(x, y, x + width, y + height)
    }
}

/// Works for streamed assets that arrive after their menu has opened and for
/// texture replacement without rebuilding the menu or decoding another image.
pub(super) fn frame_photos(
    images: Res<Assets<Image>>,
    mut cards: Query<(&PhotoCrop, &mut ImageNode)>,
) {
    for (crop, mut picture) in &mut cards {
        if let Some(image) = images.get(&picture.image) {
            let bounds = crop.bounds(image.size_f32());
            if picture.rect != Some(bounds) {
                picture.rect = Some(bounds);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn previews_preserve_subject_at_both_distribution_qualities() {
        for center in [568., 604., 638., 694.] {
            let crop = PhotoCrop::new(84. / 76., center / 1136.);
            for image in [vec2(1136., 456.), vec2(256., 103.), vec2(512., 206.)] {
                let r = crop.bounds(image);
                assert!(r.min.cmpge(Vec2::ZERO).all() && r.max.cmple(image).all());
                assert!((r.center().x / image.x - center / 1136.).abs() < 1e-5);
                assert!((r.width() / r.height() - 84. / 76.).abs() < 1e-5);
                assert!((r.height() - image.y).abs() < 0.01);
            }
        }
        let crop = PhotoCrop::new(1.5, 0.5);
        assert_eq!(
            crop.bounds(vec2(696., 348.)),
            Rect::new(87., 0., 609., 348.)
        );
        assert_eq!(
            crop.bounds(vec2(448., 224.)),
            Rect::new(56., 0., 392., 224.)
        );
    }
}
