# Aeri Room Ambience

[English](README.md) · **Deutsch**

**Deine Lampen nehmen die Farben des Covers an, das [Aeri](https://github.com/grapedjuice/aeri) gerade spielt.** Aeri ist eine App für YouTube Music. Das hier ist ein kleines Windows-Programm neben der Uhr, du wählst, welche Lampen mitmachen.

![Gezeichneter Raum: Wandpanels, Lichtstreifen und Stehlampe gleiten beim Liedwechsel von Rot zu Türkis](docs/lamps.gif)

<sub>Eine Zeichnung, kein Foto. Die Farben hat das Programm so an nachgespielte Lampen geschickt.</sub>

- **Geht mit** Farblampen in [Home Assistant](https://www.home-assistant.io), Nanoleaf-Panels und Magic-Home-LED-Controllern. Die letzten beiden brauchen kein Home Assistant.
- **Eine Farbe oder ein Verlauf:** Bei Nanoleaf zeigt jedes Panel eine andere Stelle des Covers, langsam drehend. Ein Magic-Home-Streifen wandert durch die Farben des Covers. Lampen in Home Assistant bekommen die Hauptfarbe des Lieds.
- **Geht mit Automix mit:** Mit [Aeri Automix](https://github.com/dominikca32-maker/aeri-automix) gleiten die Lampen über die Länge des Übergangs zu den Farben des nächsten Lieds.
- **Alles kommt zurück:** Schließt du Aeri oder schaltest eine Lampe im Menü ab, bekommt sie ihre vorherige Farbe, ihren Effekt und ihre Helligkeit wieder, auch nach einem Absturz.
- **Ausgeschaltete Lampen bleiben aus.**
- **Warm statt weiß:** Weiße und graue Cover werden zu warmem Lampenlicht.
- **Helligkeit** in Stufen, in Prozent von dem, was die Lampe vorher hatte.

![Das Menü neben der Uhr mit den Lampen zur Auswahl](docs/menu.png)

## Loslegen

1. `aeri-room-ambience.exe` unter [Releases](https://github.com/dominikca32-maker/aeri-room-ambience/releases) herunterladen und in einen eigenen Ordner legen. Es gibt kein Installationsprogramm. Die exe ist nicht signiert, Windows warnt beim ersten Start deshalb vielleicht.
2. In Aeri in den Einstellungen unter **Verbindungen** den Schalter **Stream Deck** einschalten. Von dort kommen Lied und Cover, ein Stream Deck brauchst du nicht.
3. Starten und auf das Lampen-Symbol neben der Uhr klicken.
4. **Mit Home Assistant:** **Home Assistant verbinden** wählen, Adresse und ein langlebiges Zugriffstoken eingeben (in Home Assistant: unten links auf deinen Namen, **Sicherheit**).
5. **Lampen suchen** wählen, dann unter **Lampen** die gewünschten anhaken.
6. **Nanoleaf:** Beim ersten Mal den Einschaltknopf 5 bis 7 Sekunden halten, bis die Lämpchen blinken, dann auf OK klicken.

![Das Fenster für Home Assistant](docs/setup-de.png)

Ist eine Nanoleaf auch in Home Assistant, erscheint sie doppelt. Hak nur die direkte an, denn nur die kann den Verlauf zeigen.

## Deine Daten

Dahinter stehen kein Konto und kein Server. Das Programm spricht mit Aeri auf deinem PC, mit deinen Lampen und Home Assistant und holt das Cover von der Adresse, die Aeri nennt. Das Token für Home Assistant und der Schlüssel der Nanoleaf liegen verschlüsselt für deinen Windows-Benutzer neben der exe, das Token geht nur an die eingegebene Adresse. Bei einer Adresse mit `http://` läuft es unverschlüsselt durch dein Heimnetz, wie im Browser auch.

Gib nur die exe weiter, nicht den Ordner: In `lamps.txt`, der `.ini` und der `.log` stehen die Namen deiner Lampen.

## Getestet mit

Während der Entwicklung mit Nanoleaf Light Panels, einem einfachen RGB-Controller von Magic Home und Home Assistant. Die direkte Verbindung zur Nanoleaf und die Suche in dieser Version wurden nur mit nachgespielten Geräten geprüft. Andere Nanoleaf-Modelle, RGBW-Controller und einzeln ansteuerbare Streifen sind ungetestet. Rückmeldungen sind willkommen.

## Von außen schalten

Für ein Stream Deck oder eine Verknüpfung: `aeri-room-ambience.exe --switch <was>`, dabei ist `<was>` eines von `ambience`, `gradient`, `all` (alle Lampen an, oder aus, wenn alle an sind), `brighter`, `dimmer` oder der Name einer Lampe aus `lamps.txt`. Die Namen dort kannst du ändern. Jeder Aufruf schaltet um. Rückgabe 0: abgeschickt, 1: läuft nicht, 2: unbekannt. Der Stand steht in `aeri-room-ambience.ini`. `--exit` beendet es und gibt den Lampen ihr Licht zurück.

## Auch der Desktop?

[Aeri Wallpaper](https://github.com/dominikca32-maker/aeri-wallpaper) zeigt dieselben Farben als Windows-Hintergrund. Beide Programme laufen auch einzeln. [Alles in einem Download](https://github.com/dominikca32-maker/aeri-all-in-one), mit einer Aeri-Version, die Lieder wie ein DJ mischt.

## Lizenz

GPL-3.0, siehe [LICENSE](LICENSE). Die Farben werden wie in Aeri berechnet (GPL-3.0). Dies ist ein inoffizielles Zusatzprogramm und stammt nicht von den Entwicklern von Aeri, Home Assistant, Nanoleaf oder Magic Home.
