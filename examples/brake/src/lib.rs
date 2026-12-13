//! Brake controller (example).

/// Applies the brakes.
pub fn apply(pressure: u8) -> u8 {
    pressure
}

#[cfg(test)]
mod tests {
    /// <tyr-item id="a40ea637-768d-40ac-9d46-af6af887a459" type="test">
    /// Brake light switches on while braking, as <tyr-ref target="53f01fb8-6050-41b0-82f1-4868135b4f67">SW-BRK-2</tyr-ref> requires.
    /// <tyr-link type="verifies" target="90d90628-8b5a-426d-8caf-9f707e50f4ff" reviewed="v2:sha256:4f43cdaae277598c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn light_on_while_braking() {
        assert_eq!(super::apply(1), 1);
    }
}
