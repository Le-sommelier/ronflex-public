# Ronflex

**A Mac app for artists who sell their work: quotes, invoices, pricing and French tax estimates.**

I built it for a working artist, to replace a spreadsheet and a basic invoicing app. The interface is in French and follows French rules for *artistes-auteurs*. Everything shown here is fictional.

![Quote editor with a live A4 page](docs/images/quote.png)

## What it does

- **Quotes and invoices:** edit next to a live A4 page, then export the PDF or prepare the email. A quote becomes an invoice in one step, with its deposit deducted.
- **Pricing workshop:** set materials, hours and gallery commission to see what is left after charges. It also works backwards from the income you want.
- **Supplier documents:** attach quotes and invoices to a job to see the real margin.
- **Progress:** income by month, quarter or year, compared with the year before.
- **Tax estimates:** social contributions, income tax, VAT thresholds and a declaration checklist.
- **Sync between Macs:** through a shared Google Drive folder, with no server.

| Pricing workshop | Progress |
|---|---|
| ![Pricing workshop](docs/images/pricing.png) | ![Income over time](docs/images/progress.png) |

## Try it

You need a Mac with stable Rust, Python 3 and the Xcode command line tools.

```sh
./build-app.sh
python3 scripts/make-demo.py demo-data
dist/Ronflex.app/Contents/MacOS/Ronflex --data-dir demo-data
```

The script generates about three years of invented activity: 12 clients, their quotes and invoices, and supplier PDFs.

## How it works

It is a native app in Rust and egui, with a small Swift helper that renders PDF previews.

| File | Role |
|---|---|
| `src/model.rs` | Clients, documents, products, materials and rates |
| `src/store.rs` | One JSON file per item, sync, merging and daily backups |
| `src/pricing.rs` | Price to net income, and back |
| `src/tax.rs` | Income, contributions and VAT |
| `src/layout.rs`, `src/pdf.rs` | A4 layout and a PDF writer with embedded fonts |
| `src/ui/` | One file per screen |

**Why one file per item?** Google Drive syncs whole files. With small files, two Macs can edit different documents without a conflict. If both edit the same item, the latest change wins.

## Limits

- Tax figures are estimates based on 2026 rates. Check them with URSSAF and the tax office.
- It is not a certified French e-invoicing platform.
- The app is signed locally and not notarized by Apple.

## Licence

[PolyForm Noncommercial 1.0.0](LICENSE.md). You can read, run, change and share the code for noncommercial purposes. Selling it or using it commercially is not allowed. This makes the project source-available rather than open source.

The Ronflex name is not covered by this licence.

## Credits

*Ronflex* is Snorlax's French name, used here as a nickname. This is an unofficial project, not affiliated with or endorsed by Nintendo, Creatures, GAME FREAK or The Pokémon Company.
