//! Étude de faisabilité : affiche le Markdown reconstruit d'un PDF.
//! `cargo run -p pdf-core --features pdfium --example layout_probe -- fichier.pdf`

fn main() {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage : layout_probe fichier.pdf");
        std::process::exit(2);
    };
    match pdf_core::layout::analyze(&pdf_core::InputFile::new(&path), false) {
        Ok(pages) => print!(
            "{}",
            pdf_core::markdown::render(&pages, &|p, i| format!("images/page{p}-{i}.png"))
        ),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}
