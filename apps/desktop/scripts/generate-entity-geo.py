#!/usr/bin/env python3
"""Builds src/lib/entity-geo-data.json from GeoNames extracts. Runs offline.

    python3 -I apps/desktop/scripts/generate-entity-geo.py INPUT_DIR [--check]

INPUT_DIR holds cities15000.zip, AR.zip and countryInfo.txt, downloaded from
https://download.geonames.org/export/dump/ (CC BY 4.0). `--check` compares
instead of writing. Country labels come from the CLDR data of the `node` on
PATH; its version is recorded in the output, so use the same one to reproduce it.

Contents: every country and capital, cities from 100,000 inhabitants, and every
Argentine populated place, neighbourhoods included. Outside Argentina, sections
of a city (PPLX) and abandoned or historical places are left out.

GeoNames does not say which language an alternate name is in, so they are not
copied in bulk. SPANISH holds the Spanish labels, and each one must exist among
the alternates of its place unless marked with "!".
"""

import hashlib
import json
import re
import subprocess
import sys
import unicodedata
import zipfile
from pathlib import Path

OUTPUT = Path(__file__).resolve().parent.parent / "src/lib/entity-geo-data.json"
MIN_POPULATION = 100_000
SKIPPED_ABROAD = {"PPLX", "PPLH", "PPLQ", "PPLW", "PPLCH"}

# Intl maps these dissolved codes to a successor state.
DISSOLVED = {"AN": "Antillas Neerlandesas", "CS": "Serbia y Montenegro"}
COUNTRY_LABELS = {"HK": "Hong Kong", "MO": "Macao", "MM": "Myanmar", "TL": "Timor Oriental"}
COUNTRY_VARIANTS = {
    "AE": ["EAU"],
    "BY": ["Belarús"],
    "CD": ["Congo-Kinshasa", "Zaire"],
    "CG": ["Congo-Brazzaville"],
    "CZ": ["República Checa"],
    "FK": ["Malvinas"],
    "GB": ["Gran Bretaña"],
    "IR": ["Persia"],
    "LK": ["Ceilán"],
    "MM": ["Birmania", "Burma"],
    "MX": ["Méjico"],
    "NL": ["Holanda"],
    "PS": ["Palestina"],
    "SZ": ["Suazilandia"],
    "TH": ["Siam"],
    "TL": ["Timor-Leste"],
    "US": ["Estados Unidos de América", "EE. UU.", "EE.UU.", "EEUU", "USA"],
    "VA": ["Vaticano"],
}

# Capitals whose countryInfo spelling or feature code does not single out one
# record. Codes mapped to None belong to a successor state that lists them.
CAPITAL_IDS = {"EH": "2462881", "IL": "281184", "PS": "7303419", "AN": None, "CS": None}

# "CC GeoNames name = Spanish label | more variants". "!" skips the alternate check.
SPANISH = """
AE Abu Dhabi = Abu Dabi
AE Dubai = Dubái
AM Yerevan = Ereván
AR Buenos Aires = Buenos Aires | !Ciudad Autónoma de Buenos Aires | !Ciudad de Buenos Aires | !CABA | !Capital Federal
AR Catamarca = Catamarca | !San Fernando del Valle de Catamarca
AT Vienna = Viena | Wien
AU Sydney = Sídney
AZ Baku = Bakú
BD Dhaka = Daca
BE Antwerp = Amberes | Antwerpen
BE Brugge = Brujas
BE Brussels = Bruselas | Bruxelles
BE Gent = Gante
BE Liège = Lieja
BG Sofia = Sofía
BR Brasília = Brasilia
BR Rio de Janeiro = Río de Janeiro
BR São Paulo = São Paulo | !San Pablo
BT Thimphu = Timbu
CD Kinshasa = Kinsasa
CH Basel = Basilea
CH Bern = Berna
CH Geneva = Ginebra | Genève
CH Lausanne = Lausana
CH Zürich = Zúrich
CI Abidjan = Abiyán
CI Yamoussoukro = Yamusukro
CM Yaoundé = Yaundé
CN Beijing = Pekín | Peking
CN Guangzhou = Cantón
CN Nanjing = Nankín
CN Shanghai = Shanghái
CZ Prague = Praga | Praha
DE Aachen = Aquisgrán
DE Berlin = Berlín
DE Bremen = Bremen | Brema
DE Dresden = Dresde
DE Frankfurt am Main = Fráncfort del Meno | Fráncfort
DE Freiburg = Friburgo de Brisgovia
DE Hamburg = Hamburgo
DE Köln = Colonia
DE Mainz = Maguncia
DE Munich = Múnich | München
DE Nuremberg = Núremberg | Nürnberg
DE Regensburg = Ratisbona
DJ Djibouti = Yibuti
DK Copenhagen = Copenhague | København
DZ Algiers = Argel
DZ Oran = Orán
EE Tallinn = Tallin
EG Alexandria = Alejandría
EG Cairo = El Cairo
EG Giza = Guiza
EH Laayoune = El Aaiún
ES A Coruña = La Coruña
ES Donostia / San Sebastián = San Sebastián | Donostia
ET Addis Ababa = Adís Abeba
FK Stanley = Puerto Argentino | Puerto Stanley | Port Stanley
FR Bordeaux = Burdeos
FR Marseille = Marsella
FR Nice = Niza
FR Paris = París
FR Strasbourg = Estrasburgo
FR Toulouse = Toulouse | Tolosa
GB Edinburgh = Edimburgo
GB London = Londres
GE Tbilisi = Tiflis
GF Cayenne = Cayena
GR Athens = Atenas
GR Thessaloníki = Salónica
GT Guatemala City = Ciudad de Guatemala
HT Port-au-Prince = Puerto Príncipe
CU Havana = La Habana
ID Jakarta = Yakarta
IE Dublin = Dublín
IL Jerusalem = Jerusalén
IN Kolkata = Calcuta
IN Mumbai = Bombay
IN New Delhi = Nueva Delhi
IQ Baghdad = Bagdad
IQ Basrah = Basora
IR Isfahan = Isfahán
IR Tehran = Teherán
IS Reykjavík = Reikiavik
IT Bologna = Bolonia
IT Florence = Florencia | Firenze
IT Genoa = Génova | Genova
IT Milan = Milán | Milano
IT Naples = Nápoles | Napoli
IT Rome = Roma
IT Turin = Turín | Torino
JO Amman = Amán
JP Kyoto = Kioto
JP Tokyo = Tokio
KH Phnom Penh = Nom Pen
KP Pyongyang = Pionyang
KR Seoul = Seúl
KW Kuwait City = Ciudad de Kuwait
KZ Astana = Astaná
LA Vientiane = Vientián
LT Vilnius = Vilna
LU Luxembourg = Luxemburgo
LY Tripoli = Trípoli
MA Fes = Fez
MA Marrakesh = Marrakech
MA Tangier = Tánger
MC Monaco = Mónaco
MD Chisinau = Chisináu
MN Ulan Bator = Ulán Bator
MR Nouakchott = Nuakchot
MT Valletta = La Valeta
MV Male = Malé
MX Mexico City = Ciudad de México | !México D. F. | !CDMX
NC Nouméa = Numea
NL Amsterdam = Ámsterdam
NL Rotterdam = Róterdam
NL The Hague = La Haya | Den Haag
NP Kathmandu = Katmandú
OM Muscat = Mascate
PA Panama City = Ciudad de Panamá
PL Kraków = Cracovia
PL Warsaw = Varsovia | Warszawa
PL Wrocław = Breslavia
PS East Jerusalem = !Jerusalén Este
PT Lisbon = Lisboa
PT Porto = Oporto
RO Bucharest = Bucarest
RS Belgrade = Belgrado | Beograd
RU Moscow = Moscú | Moskva
RU Saint Petersburg = San Petersburgo | Leningrado
SA Jeddah = !Yeda
SA Madinah = Medina
SA Makkah = La Meca
SA Riyadh = Riad
SD Khartoum = Jartum
SE Gothenburg = Gotemburgo | Göteborg
SE Stockholm = Estocolmo
SG Singapore = Singapur
SI Ljubljana = Liubliana
SO Mogadishu = Mogadiscio
SY Aleppo = Alepo
SY Damascus = Damasco
TD N'Djamena = Yamena
TJ Dushanbe = !Dusambé
TM Ashgabat = Asjabad
TN Tunis = Túnez
TR Istanbul = Estambul | Constantinopla
TR İzmir = Esmirna
TW Taipei = Taipéi
UA Kyiv = Kiev
UA Lviv = Leópolis
UA Odesa = Odesa | Odessa
US New York City = Nueva York | New York
US Philadelphia = Filadelfia
US Washington = Washington D. C. | Washington
UZ Tashkent = Taskent
VA Vatican City = Ciudad del Vaticano
VN Hanoi = Hanói
VN Ho Chi Minh City = Ciudad Ho Chi Minh | Saigón
YE Sanaa = Saná
ZA Cape Town = Ciudad del Cabo
"""


def fold(text):
    text = unicodedata.normalize("NFD", text)
    return "".join(c for c in text if not unicodedata.combining(c)).casefold()


def unique(name, original, variants):
    """The source name when it is not `name`, then variants that add something:
    no blanks and no repeats by case or accents."""
    kept = [original] if original.casefold() != name.casefold() else []
    seen = {fold(name), fold(original)}
    for variant in map(clean, variants):
        if variant and fold(variant) not in seen:
            seen.add(fold(variant))
            kept.append(variant)
    return kept


def clean(text):
    """NFC, single spaces, no invisible characters (GeoNames has a few)."""
    text = unicodedata.normalize("NFC", text.replace("|", " "))
    return " ".join("".join(c for c in text if unicodedata.category(c) != "Cf").split())


def plain(text):
    """Letters that accent folding leaves alone, and typographic apostrophes."""
    pairs = zip("łŁøØđĐðÐıæÆßœŒ‘’ʻʼ–", "l L o O d D d D i ae Ae ss oe Oe ' ' ' ' -".split())
    return text.translate(str.maketrans(dict(pairs)))


def zipped(path):
    with zipfile.ZipFile(path) as archive:
        lines = archive.read(path.stem + ".txt").decode("utf-8").split("\n")
        date = archive.getinfo(path.stem + ".txt").date_time[:3]
    return [line.split("\t") for line in lines if line], "%04d-%02d-%02d" % date


def cldr_labels(codes):
    script = """
      const [ar, es] = ['es-AR', 'es'].map((l) => new Intl.DisplayNames(l, { type: 'region' }))
      const labels = JSON.parse(process.argv[1]).map((c) => [c, [ar.of(c), es.of(c)]])
      console.log(JSON.stringify([process.versions.cldr, Object.fromEntries(labels)]))"""
    result = subprocess.run(
        ["node", "-e", script, json.dumps(codes)], check=True, capture_output=True, text=True
    )
    return json.loads(result.stdout)


def spanish_labels(places):
    """Maps geonameid to (label, variants), checked against the source names."""
    labels = {}
    for line in SPANISH.strip().splitlines():
        key, _, value = line.partition(" = ")
        country, name = key.split(" ", 1)
        matches = [p for p in places.values() if p[8] == country and p[1] == name]
        if not matches:
            sys.exit(f"SPANISH: no selected place for {key!r}")
        place = max(matches, key=lambda p: (p[7] == "PPLC", int(p[14])))
        known = {fold(text) for text in [place[1], place[2], *place[3].split(",")]}
        names = [text.strip() for text in value.split("|")]
        for text in names:
            if not text.startswith("!") and fold(text) not in known:
                sys.exit(f"SPANISH: {text!r} is not a GeoNames alternate of {key!r}")
        names = [text.lstrip("!") for text in names]
        labels[place[0]] = (names[0], names[1:])
    return labels


def build(source):
    cities, snapshot = zipped(source / "cities15000.zip")
    argentina, _ = zipped(source / "AR.zip")
    info = (source / "countryInfo.txt").read_text(encoding="utf-8").splitlines()
    countries = [line.split("\t") for line in info if line and not line.startswith("#")]
    cldr, labels = cldr_labels([row[0] for row in countries])

    rows = {}
    for row in countries:
        code, english = row[0], clean(row[4])
        local, general = [DISSOLVED[code]] * 2 if code in DISSOLVED else labels[code]
        name = COUNTRY_LABELS.get(code, local)
        variants = unique(name, english, [general, *COUNTRY_VARIANTS.get(code, [])])
        rows[row[16]] = ("p", code, name, variants)

    by_id = {row[0]: row for row in cities}
    capitals = {row[0]: "" for row in cities if row[7] == "PPLC"}
    missing = []
    for row in countries:
        code, capital = row[0], row[5].strip()
        if not capital or CAPITAL_IDS.get(code, "") is None:
            continue
        found = [i for i in capitals if by_id[i][8] == code]
        found = [CAPITAL_IDS[code]] if code in CAPITAL_IDS else found
        if found:
            capitals[found[0]] = capital
        else:
            missing.append((code, capital))

    places = {
        row[0]: row
        for row in cities
        if row[0] in capitals
        or (int(row[14]) >= MIN_POPULATION and row[7] not in SKIPPED_ABROAD)
    }
    places.update({row[0]: row for row in argentina if row[6] == "P"})
    spanish = spanish_labels(places)
    for place in places.values():
        original = clean(re.sub(r"\s*\(historical\)$", "", place[1]))
        name, extra = spanish.get(place[0], (original, []))
        # "Halle (Saale)" is also written "Halle".
        short = re.sub(r"\s*\([^)]*\)$", "", original)
        variants = [plain(original), short, *extra]
        kind = "c" if place[0] in capitals else "l"
        variants.append(capitals.get(place[0], ""))
        rows[place[0]] = (kind, place[8], name, unique(name, original, variants))
    for code, capital in missing:
        name = {"IO": "Diego García"}.get(code, capital)
        rows[f"capital:{code}"] = ("c", code, name, unique(name, capital, []))

    order = {"p": 0, "c": 1, "l": 2}
    ordered = sorted(
        rows.items(),
        key=lambda item: (order[item[1][0]], item[1][1], not item[0].isdigit(), item[0].zfill(12)),
    )
    hashes = {
        name: hashlib.sha256((source / name).read_bytes()).hexdigest()
        for name in ("cities15000.zip", "AR.zip", "countryInfo.txt")
    }
    return {
        "meta": {
            "format": 1,
            "source": "GeoNames",
            "sourceUrl": "https://download.geonames.org/export/dump/",
            "snapshot": snapshot,
            "license": "CC-BY-4.0",
            "licenseUrl": "https://creativecommons.org/licenses/by/4.0/",
            "attribution": "Contains data from GeoNames (https://www.geonames.org), CC BY 4.0. "
            "Modified: selected, relabelled in Spanish and reduced to names.",
            "countryLabels": f"Unicode CLDR {cldr} (es-AR, es)",
            "sha256": hashes,
        },
        "entries": ["|".join([key, kind, *rest, *names]) for key, (kind, *rest, names) in ordered],
    }


def main():
    arguments = [value for value in sys.argv[1:] if value != "--check"]
    if len(arguments) != 1:
        sys.exit(__doc__)
    data = build(Path(arguments[0]))
    text = json.dumps(data, ensure_ascii=False, indent=2) + "\n"
    kinds = [entry.split("|")[1] for entry in data["entries"]]
    print({kind: kinds.count(kind) for kind in "pcl"}, len(kinds), len(text.encode()), "bytes")
    if "--check" in sys.argv:
        if OUTPUT.read_text(encoding="utf-8") != text:
            sys.exit(f"{OUTPUT.name} is out of date")
        print("up to date")
    else:
        OUTPUT.write_text(text, encoding="utf-8", newline="\n")


main()
