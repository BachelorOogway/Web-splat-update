use cgmath::{Point3, Vector3};

#[derive(Debug, Clone)]
pub struct Marker {
    pub position: Point3<f32>,
    pub color: [f32; 3],
    pub scale: f32,
}

impl Marker {
    pub fn new(position: Point3<f32>, color: [f32; 3], scale: f32) -> Self {
        Self {
            position,
            color,
            scale,
        }
    }

    pub fn red(position: Point3<f32>) -> Self {
        Self::new(position, [1.0, 0.0, 0.0], 0.1)
    }

    pub fn green(position: Point3<f32>) -> Self {
        Self::new(position, [0.0, 1.0, 0.0], 0.1)
    }

    pub fn blue(position: Point3<f32>) -> Self {
        Self::new(position, [0.0, 0.0, 1.0], 0.1)
    }
}