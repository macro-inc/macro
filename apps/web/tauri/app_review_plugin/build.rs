fn main() {
    tauri_plugin::Builder::new(&["requestReview"])
        .ios_path("ios")
        .build();
}
