"""Builds a demo data folder for Ronflex: ~3 years of realistic activity for an
artiste-auteur (luminaires, sculptures, scénographie).

Usage: python3 scripts/make-demo.py <dossier-de-sortie> [profil.json à reprendre]
The folder is wiped and rebuilt. Fictional clients; dates up to "today".
"""

import base64
import hashlib
import subprocess
import tempfile
import datetime as dt
import json
import os
import random
import shutil
import sys
import uuid

OUT = sys.argv[1]
PROFILE_SRC = sys.argv[2] if len(sys.argv) > 2 else None
HERE = os.path.dirname(os.path.abspath(__file__))
TODAY = dt.date.today()
NOW = dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
random.seed(int(os.environ.get("DEMO_SEED", "3")))


def uid():
    return str(uuid.uuid4())


def write(folder, rec):
    os.makedirs(os.path.join(OUT, folder), exist_ok=True)
    with open(os.path.join(OUT, folder, rec["id"] + ".json"), "w") as f:
        json.dump(rec, f, ensure_ascii=False, indent=1)


def iso(d):
    return d.isoformat()


MARKER = ".ronflex-demo"
if os.path.exists(OUT) and os.listdir(OUT):
    # Never wipe a real data folder: only one this script created (marker file).
    if not os.path.exists(os.path.join(OUT, MARKER)):
        sys.exit(f"Refus : {OUT} n’est pas un dossier de démo (pas de fichier {MARKER}). Rien n’a été effacé.")
    shutil.rmtree(OUT)
os.makedirs(OUT, exist_ok=True)
open(os.path.join(OUT, MARKER), "w").write("Dossier de démonstration généré par scripts/make-demo.py\n")

# Profile ---------------------------------------------------------------
if PROFILE_SRC:
    profile = json.load(open(PROFILE_SRC))
else:
    sig = open(os.path.join(HERE, "..", "assets", "signature.png"), "rb").read()
    profile = {
        "name": "Camille LEFÈVRE", "status_mention": "Artiste-auteur", "siret": "12345678900011",
        "phone": "06 00 00 00 00", "email": "atelier@exemple.fr", "street": "12 rue de l’Exemple",
        "postal_code": "75011", "city": "Paris", "bank": "Banque Exemple", "holder": "Camille Lefèvre",
        "iban": "FR76 3000 6000 0112 3456 7890 189", "bic": "AGRIFRPPXXX",
        "signature_b64": base64.b64encode(sig).decode(),
    }
profile["updated_at"] = NOW
profile["revenue_goal"] = 60000
profile["tagline"] = "Luminaires · Sculptures · Scénographie"
json.dump(profile, open(os.path.join(OUT, "profil.json"), "w"), ensure_ascii=False, indent=1)

# Materials -------------------------------------------------------------
MATS = {
    "Cuivre": (20, "pièce"), "Tube acier": (12, "m"), "Pièce de fixation": (5, "pièce"),
    "Ampoule": (5, "pièce"), "Câble électrique": (5, "m"), "Douille": (8, "pièce"),
    "Laiton": (32, "plaque"), "Verre soufflé": (85, "pièce"), "Chêne massif": (60, "planche"),
    "Patine": (12, "flacon"), "Câble textile": (4, "m"), "Quincaillerie": (8, "lot"),
    "Acier corten": (45, "plaque"), "Pigments": (9, "pot"),
}
mat_ids = {}
for name, (cost, unit) in MATS.items():
    m = {"id": uid(), "updated_at": NOW, "name": name, "unit": unit, "unit_cost": cost, "supplier": ""}
    mat_ids[name] = m["id"]
    write("matieres", m)


def recipe(*items):
    return [{"id": uid(), "name": n, "quantity": q, "unit_cost": MATS[n][0], "unit": MATS[n][1], "material_id": mat_ids[n]} for n, q in items]


# Products --------------------------------------------------------------
PRODUCTS = [
    ("Lampe cuivre — Petite", "Luminaires", "Pièce unique, cuivre et acier", "H 45 cm", 800, "galerie", 9,
     recipe(("Cuivre", 1), ("Tube acier", 1), ("Pièce de fixation", 1), ("Ampoule", 1), ("Câble électrique", 1), ("Douille", 1))),
    ("Lampe cuivre — Grande", "Luminaires", "Cuivre martelé, patine brune", "H 60 cm", 890, "galerie", 14,
     recipe(("Cuivre", 2), ("Tube acier", 1.5), ("Patine", 1), ("Ampoule", 1), ("Câble textile", 2), ("Douille", 1))),
    ("Applique laiton « Halo »", "Luminaires", "Laiton brossé", "Ø 35 cm", 520, "direct", 7,
     recipe(("Laiton", 1), ("Pièce de fixation", 2), ("Ampoule", 1), ("Douille", 1), ("Câble textile", 1))),
    ("Suspension verre soufflé", "Luminaires", "Verre soufflé bouche et laiton", "Ø 40 cm", 1450, "galerie", 18,
     recipe(("Verre soufflé", 1), ("Laiton", 1), ("Câble textile", 3), ("Douille", 1), ("Ampoule", 1))),
    ("Sculpture « Équilibre »", "Sculptures", "Acier corten, pièce unique signée", "H 120 cm", 3200, "galerie", 40,
     recipe(("Acier corten", 3), ("Quincaillerie", 1), ("Patine", 2))),
    ("Série « Fragments » (petit format)", "Sculptures", "Laiton et pigments", "15 × 15 cm", 280, "direct", 3,
     recipe(("Laiton", 0.5), ("Pigments", 1))),
    ("Socle d’exposition chêne", "Scénographie", "Chêne massif huilé", "40 × 40 × 90 cm", 480, "direct", 6,
     recipe(("Chêne massif", 2), ("Quincaillerie", 1))),
]
products = []
for name, cat, desc, dims, price, channel, hours, mats in PRODUCTS:
    p = {
        "id": uid(), "updated_at": NOW, "name": name, "category": cat, "description": desc, "dimensions": dims,
        "price_ht": price, "created_at": NOW,
        "inputs": {"materials": mats, "other_costs": 0, "hours": hours, "target_hourly": 25,
                   "channel": channel, "gallery_percent": 35, "price_ht": price, "vat_rate": 5.5},
    }
    products.append(p)
    write("produits", p)

# Clients ---------------------------------------------------------------
CLIENTS = [
    ("Galerie Corail", "Galerie", "Hélène Garnier", "12 rue des Exemples", "75009", "Paris", 5),
    ("Galerie du Marais", "Galerie", "Paul Fontaine", "41 rue Vieille-du-Temple", "75004", "Paris", 4),
    ("Galerie Lumen", "Galerie", "Inès Barbier", "8 quai Saint-Antoine", "69002", "Lyon", 2),
    ("Maison Solenn", "Entreprise", "Alice Morel", "4 quai des Exemples", "44000", "Nantes", 4),
    ("Maison Leroux Architecture", "Entreprise", "Marc Leroux", "3 avenue Trudaine", "75009", "Paris", 3),
    ("Hôtel Les Tilleuls", "Entreprise", "Sophie Martel", "22 cours Mirabeau", "13100", "Aix-en-Provence", 2),
    ("Studio Nadal (scénographie)", "Entreprise", "Lucas Nadal", "15 rue des Vinaigriers", "75010", "Paris", 3),
    ("Claire Dubois", "Particulier", "", "6 rue Lepic", "75018", "Paris", 2),
    ("Antoine Meyer", "Collectionneur", "", "27 boulevard Haussmann", "75008", "Paris", 2),
    ("Julie Lambert", "Particulier", "", "4 place du Marché", "33000", "Bordeaux", 1),
    ("Fondation Aurore", "Institution", "Nadia Chevalier", "1 rue de la Paix", "67000", "Strasbourg", 1),
    ("Thomas Girard", "Particulier", "", "10 rue Oberkampf", "75011", "Paris", 1),
]
clients = []
for name, cat, contact, street, cp, city, weight in CLIENTS:
    c = {"id": uid(), "updated_at": NOW, "name": name, "category": cat, "contact": contact, "street": street,
         "postal_code": cp, "city": city, "email": name.lower().split()[0].replace("’", "") + "@exemple.fr", "phone": "", "siret": "",
         "notes": ""}
    clients.append((c, weight))
    write("clients", c)
weights = [w for _, w in clients]


def pick_client(kinds=None):
    pool = [(c, w) for c, w in clients if kinds is None or c["category"] in kinds]
    return random.choices([c for c, _ in pool], [w for _, w in pool])[0]


# Documents -------------------------------------------------------------
seq = {}


def next_seq(kind, year):
    seq[(kind, year)] = seq.get((kind, year), 0) + 1
    return seq[(kind, year)]


def line_from_product(p, qty=1, price=None):
    details = [{"id": uid(), "label": p["description"], "amount": None}, {"id": uid(), "label": p["dimensions"], "amount": None}]
    return {"id": uid(), "title": p["name"], "details": details, "note": "", "manual_price": price or p["price_ht"],
            "quantity": qty, "vat_rate": 5.5, "product_id": p["id"]}


def scenography_lines(scale):
    def amt(x):
        return round(x * scale / 10) * 10
    return [
        {"id": uid(), "title": "Main d’oeuvre", "note": "", "manual_price": 0, "quantity": 1, "vat_rate": 20,
         "details": [{"id": uid(), "label": "conception, plans techniques", "amount": amt(500)},
                     {"id": uid(), "label": "réalisation en atelier", "amount": amt(2400)},
                     {"id": uid(), "label": "pose & démontage", "amount": amt(400)}]},
        {"id": uid(), "title": "Matériaux", "note": "(montant assuré dans les délais de validité du devis fournisseur)",
         "manual_price": 0, "quantity": 1, "vat_rate": 20,
         "details": [{"id": uid(), "label": "Bois", "amount": amt(600)}, {"id": uid(), "label": "Laiton brossé", "amount": amt(350)}]},
        {"id": uid(), "title": "Transport", "note": "(optionnel)", "manual_price": amt(120), "quantity": 1, "vat_rate": 20, "details": []},
    ]


def total(lines):
    t = 0
    for l in lines:
        dets = [d["amount"] for d in l["details"] if d["amount"] is not None]
        t += (sum(dets) if dets else l["manual_price"]) * l["quantity"]
    return t


def make_lines(year):
    growth = {2024: 0.9, 2025: 1.0, 2026: 1.1}.get(year, 1.0)
    r = random.random()
    if r < 0.25:
        return scenography_lines(random.uniform(0.6, 1.4) * growth), "conception et réalisation d’éléments de scénographie"
    lines = []
    for _ in range(random.choice([1, 1, 1, 2, 2, 3])):
        p = random.choices(products, [5, 4, 4, 2, 1, 4, 3])[0]
        lines.append(line_from_product(p, qty=random.choice([1, 1, 1, 2]), price=round(p["price_ht"] * growth / 10) * 10))
    return lines, lines[0]["title"].split(" —")[0].lower() if len(lines) == 1 else "œuvres originales"


# Seasonality: how many sales per month (Dec and spring busier, August quiet).
SEASON = [1.0, 0.8, 1.2, 1.3, 1.2, 1.4, 1.0, 0.4, 1.2, 1.4, 1.6, 2.0]
docs = []
start = dt.date(2024, 1, 1)
d = start
while d <= TODAY:
    y, m = d.year, d.month
    growth = {2024: 0.7, 2025: 0.95, 2026: 1.15}.get(y, 1.15)
    n = max(0, round(random.gauss(SEASON[m - 1] * growth, 0.7)))
    for _ in range(n):
        day = random.randint(1, 28)
        when = dt.date(y, m, day)
        if when > TODAY:
            continue
        lines, prestation = make_lines(y)
        is_scen = any(l["title"] == "Main d’oeuvre" for l in lines)
        client = pick_client(["Entreprise"] if is_scen else None)
        # Devis first (accepted), then the facture.
        devis_date = when - dt.timedelta(days=random.randint(10, 35))
        devis = {"id": uid(), "updated_at": NOW, "kind": "devis", "year": devis_date.year,
                 "seq": 0, "client_id": client["id"], "reference": f"{client['contact'] or client['name']} - {prestation[:28]}",
                 "date": iso(devis_date), "prestation": prestation, "intro": "", "items": lines,
                 "deposit_percent": 50 if is_scen else 0, "created_at": NOW, "status": "accepte", "validity_days": 30,
                 "due_date": iso(devis_date)}
        docs.append(devis)
        amount = total(lines)
        due = when + dt.timedelta(days=30)
        age = (TODAY - when).days
        paid = age > 45 or (age > 12 and random.random() < 0.7)
        pay_day = min(when + dt.timedelta(days=random.randint(3, 40)), TODAY)
        deposit = round(amount * 0.5) if is_scen else 0
        f = {"id": uid(), "updated_at": NOW, "kind": "facture", "year": when.year, "seq": 0,
             "client_id": client["id"], "reference": devis["reference"], "date": iso(when), "prestation": prestation,
             "intro": "Madame, Monsieur,\nVeuillez trouver ci-dessous la facture correspondant à la prestation suivante :",
             "items": [dict(l, id=uid()) for l in lines], "deposit_percent": 0, "created_at": NOW,
             "source_devis_id": devis["id"], "due_date": iso(due), "deposit_paid": deposit,
             "deposit_date": iso(devis_date + dt.timedelta(days=5)) if deposit else None,
             "is_paid": paid, "paid_date": iso(pay_day) if paid else None,
             "payment_method": random.choice(["virement", "virement", "virement", "cheque", "carte"]),
             "service_period": ""}
        docs.append(f)
    d = (d.replace(day=28) + dt.timedelta(days=4)).replace(day=1)

# Devis still open: sent, drafts, refused.
for k, status in enumerate(["envoye", "envoye", "envoye", "brouillon", "brouillon", "refuse", "refuse"]):
    when = TODAY - dt.timedelta(days=random.randint(2, 40) if status != "refuse" else random.randint(60, 200))
    lines, prestation = make_lines(when.year)
    client = pick_client()
    docs.append({"id": uid(), "updated_at": NOW, "kind": "devis", "year": when.year, "seq": 0,
                 "client_id": client["id"], "reference": f"{client['contact'] or client['name']} - {prestation[:28]}",
                 "date": iso(when), "prestation": prestation, "intro": "", "items": lines,
                 "deposit_percent": 30, "created_at": NOW, "status": status, "validity_days": 30, "due_date": iso(when)})

# Number everything in date order, per kind and year.
docs.sort(key=lambda x: (x["date"], x["kind"]))
for doc in docs:
    doc["seq"] = next_seq(doc["kind"], doc["year"])
    write("documents", doc)

# Pièces externes: supplier quotes on some devis, supplier invoices on their factures.
SUPPLIERS = [
    ("Bois & Co", "Chêne massif et contreplaqué", [("Planche chêne massif 27 mm", 4, 62), ("Contreplaqué bouleau 18 mm", 3, 48), ("Découpe numérique", 1, 90)]),
    ("Fonderie Martin", "Pièces laiton coulées", [("Moulage laiton, pièce selon plan", 2, 140), ("Finition brossée", 2, 35)]),
    ("Verrerie de Biot", "Verre soufflé sur mesure", [("Globe verre soufflé Ø 30 cm", 2, 120), ("Teinte ambre", 2, 18)]),
    ("Tissus Lemaire", "Tissus et tapis", [("Velours coton, le mètre", 12, 24), ("Feutre de laine, le mètre", 6, 31)]),
    ("Transports Rapides", "Transport et manutention", [("Transport atelier → site, véhicule 12 m³", 1, 180), ("Manutention 2 personnes", 2, 45)]),
]


def sanitize(t, n):
    t = "".join("-" if c in '/\\:*?"<>|\n\r\t' else c for c in t)
    t = " ".join(t.split()).strip(".- ")
    return (t[:n].rstrip()) or "Sans nom"


def supplier_pdf(supplier, subject, lines, kind, number, client, long=False, factor=1.0):
    rows = []
    total_ht = 0
    head = f"{supplier.upper()}\n{subject}\n\n{'DEVIS' if kind == 'devis' else 'FACTURE'} N° {number}\nClient : {profile['name']} — pour le projet {client}\nDate : {TODAY.strftime('%d/%m/%Y')}\n\n"
    rows.append(f"{'Désignation':<46}{'Qté':>5}{'PU HT':>10}{'Total HT':>11}")
    rows.append("-" * 72)
    for k in range(1):
        for label, q, pu in lines:
            pu = round(pu * factor, 2)
            lab = label
            rows.append(f"{lab[:45]:<46}{q:>5}{pu:>10.2f}{q * pu:>11.2f}")
            total_ht += q * pu
    rows.append("-" * 72)
    tva = total_ht * 0.2
    rows += [f"{'Total HT':>62}{total_ht:>10.2f}", f"{'TVA 20 %':>62}{tva:>10.2f}", f"{'Total TTC':>62}{total_ht + tva:>10.2f}"]
    rows += ["", "Conditions : acompte de 30 % à la commande, solde à la livraison.", "Validité de l’offre : 30 jours."]
    if long:
        rows += ["", "CONDITIONS GÉNÉRALES DE VENTE", ""] + [f"Article {i}. " + ("Les marchandises voyagent aux risques du destinataire. " * 6) for i in range(1, 26)]
    txt = tempfile.NamedTemporaryFile("w", suffix=".txt", delete=False)
    txt.write(head + "\n".join(rows) + "\n")
    txt.close()
    pdf = subprocess.run(["cupsfilter", txt.name], capture_output=True).stdout
    os.unlink(txt.name)
    return pdf, round(total_ht, 2)


by_id = {x["id"]: x for x in docs}
client_name = {c["id"]: c["name"] for c, _ in clients}
candidates = [x for x in docs if x["kind"] == "devis" and x["status"] in ("accepte", "envoye")]
random.shuffle(candidates)
n_pieces = 0
for i, devis in enumerate(candidates[:14]):
    picks = random.sample(SUPPLIERS, random.choice([1, 1, 2, 3]))
    # Supplier costs: 15–35 % of what he charges, split between the suppliers.
    devis_total = total(devis["items"])
    for j, (sup, subject, lines) in enumerate(picks):
        base = sum(q * pu for _, q, pu in lines)
        factor = devis_total * random.uniform(0.15, 0.35) / len(picks) / base
        for kind, target in [("devis", devis)] + [("facture", f) for f in docs if f["kind"] == "facture" and f.get("source_devis_id") == devis["id"] and random.random() < 0.6]:
            aid = uid()
            number = f"{'D' if kind == 'devis' else 'F'}{random.randint(1000, 9999)}"
            pdf, amount = supplier_pdf(sup, subject, lines, kind, number, client_name.get(target["client_id"], ""), long=(i == 0 and j == 0 and kind == "devis"), factor=factor)
            if not pdf:
                continue
            client = client_name.get(target["client_id"])
            folder = os.path.join("Pièces externes", str(target["year"]),
                                  f"{'Devis' if target['kind'] == 'devis' else 'Facture'} {target['year'] % 1000:03d}{target['seq']:03d}" + (f" - {sanitize(client, 40)}" if client else ""))
            stem = f"{'Devis' if kind == 'devis' else 'Facture'} {number} {sup}"
            name = f"{sanitize(stem, 70)} [{aid.replace('-', '')[:8]}].pdf"
            rel = os.path.join(folder, name)
            os.makedirs(os.path.join(OUT, folder), exist_ok=True)
            with open(os.path.join(OUT, rel), "wb") as fh:
                fh.write(pdf)
            if kind == "facture":
                amount = round(amount * random.uniform(1.0, 1.08), 2)
            write("pieces", {
                "id": aid, "updated_at": NOW, "doc_id": target["id"], "supplier": sup,
                "title": f"{'Devis' if kind == 'devis' else 'Facture'} {number} — {subject}", "kind": kind,
                "amount_ht": amount, "date": target["date"], "notes": "", "original_name": stem + ".pdf",
                "rel_path": rel, "sha256": hashlib.sha256(pdf).hexdigest(), "size": len(pdf), "created_at": NOW,
            })
            n_pieces += 1
print(f"{n_pieces} pièces externes")

# Declarations: URSSAF payments already made.
for year in (2025, 2026):
    pays = []
    for (mo, day) in [(1, 15), (4, 15), (7, 15), (10, 15)]:
        date = dt.date(year, mo, day)
        if date <= TODAY:
            pays.append({"id": uid(), "date": iso(date), "label": f"Appel provisionnel T{(mo - 1) // 3 + 1}", "amount": 850 if year == 2025 else 1100})
    rec = {"id": str(uuid.UUID(int=0xDEC1A000000000000000000000000000 + year)), "updated_at": NOW, "year": year,
           "done": ["urssaf", "impots", "csg", "echeancier"] if year == 2025 else [], "urssaf_payments": pays,
           "extra_receipts": [{"id": uid(), "date": iso(dt.date(year, 6, 14)), "label": "Vente sur un salon (espèces)", "amount": 420}],
           "notes": ""}
    write("declarations", rec)

yearly = {}
for x in docs:
    if x["kind"] == "facture" and x["is_paid"]:
        yy = int(x["paid_date"][:4])
        yearly[yy] = yearly.get(yy, 0) + total(x["items"])
print("encaissé par année :", {k: round(v) for k, v in sorted(yearly.items())})
n_f = sum(1 for x in docs if x["kind"] == "facture")
n_d = sum(1 for x in docs if x["kind"] == "devis")
print(f"Démo créée dans {OUT} : {len(clients)} clients, {len(products)} produits, {n_d} devis, {n_f} factures")
