//! A rolagem sobre um ícone, em degraus de 120 (um "clique" da roda), que é o que os apps esperam.

/// Pixels de um touchpad que valem um degrau.
const PIXELS_PER_NOTCH: f64 = 30.0;

#[derive(Default)]
pub struct Steps {
    pixels: f64,
    wheel: f64,
}

impl Steps {
    /// Delta de roda, em degraus (frações nas rodas de alta resolução).
    pub fn wheel(&mut self, delta: f64) -> Option<i32> {
        self.wheel += delta * 120.0;
        let step = self.wheel.round() as i32;
        if step.abs() < 15 {
            return None;
        }
        self.wheel = 0.0;
        Some(step)
    }

    /// Delta de touchpad, em pixels: junta até dar um degrau inteiro.
    pub fn pixels(&mut self, delta: f64) -> Option<i32> {
        self.pixels += delta;
        let notches = (self.pixels / PIXELS_PER_NOTCH).trunc();
        self.pixels -= notches * PIXELS_PER_NOTCH;
        Some(notches as i32 * 120).filter(|&s| s != 0)
    }
}
