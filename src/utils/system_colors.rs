pub mod system_colors {
    use windows::UI::ViewManagement::UISettings; // Assumiamo che questa importazione sia corretta

    // Definizioni ipotetiche per compilare l'esempio, devi sostituirle con le tue reali
    // In un progetto reale, queste dovrebbero essere importate correttamente.
    #[derive(Debug)]
    pub struct Color {
        pub R: u8,
        pub G: u8,
        pub B: u8,
        pub A: u8,
    }

    #[derive(Debug)]
    pub enum UIColorType {
        Accent,
        // Altre varianti...
    }

    // Implementazione richiesta
    pub fn system_accent_color() -> Option<String> {
        // Tenta di ottenere le impostazioni, se fallisce (err), restituisce None.
        let settings = UISettings::new().ok()?;

        // Tenta di ottenere il colore accent, se fallisce (err), restituisce None.
        let color = settings.GetColorValue(UIColorType::Accent).ok()?;

        // Formatta il colore come stringa RGBA
        let color_rgb = format!("rgba({},{},{},{})", color.R, color.G, color.B, color.A);
        Some(color_rgb)
    }
}
