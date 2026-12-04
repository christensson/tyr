//! Brake controller (example).

/// Applies the brakes.
pub fn apply(pressure: u8) -> u8 {
    pressure
}

#[cfg(test)]
mod tests {
    /// <tyr-item id="a40ea637-768d-40ac-9d46-af6af887a459" type="test">
    /// Brake light switches on while braking.
    /// <tyr-link type="verifies" target="90d90628-8b5a-426d-8caf-9f707e50f4ff" reviewed="sha256:296df5deee0445fc"/>
    /// </tyr-item>
    #[test]
    fn light_on_while_braking() {
        assert_eq!(super::apply(1), 1);
    }
}
