mod slow {
    /// <tyr-item id="aaaaaaaa-0000-4000-8000-000000000012" type="test" key="T-2">
    /// Releases.
    /// </tyr-item>
    #[test]
    fn releases() {
        brake.release();

        assert_eq!(brake.force(), 0);
    }
}
