# Privacy policy

Rusty Explorer has no telemetry, no analytics, no crash reporting and no accounts. It does not collect, store or send any information about
you, your files or how you use it.

This program will not transfer any information to other networked systems unless specifically requested by the user or the person
installing or operating it. The connections it can make are listed here, each with what starts it and how to turn it off.

| Connection | When | What is sent | How to turn it off |
|---|---|---|---|
| **Updates** from GitHub (`api.github.com`, `github.com`) | Every two hours, only while Settings › About › "Download updates automatically" is on, and when you press "Check for updates" | An ordinary request for the list of releases, then the download of the new version | Turn "Download updates automatically" off. The Microsoft Store edition asks the Store instead, and the Store installs the update |
| **Updates** in this fork's builds (`api.github.com`, `github.com`) | Only when you press Settings › About › "Check for updates", and once a little after the start while "Check for a new version at start" is on (off by default) | The list of this repository's releases; the new `Setup.exe` and its `.sha256` only when you press "Download and verify" | Leave "Check for a new version at start" off and do not press the button |
| **Add-on catalogue** from GitHub (`raw.githubusercontent.com`) | When you open Settings › Add-ons, and when you install an add-on | An ordinary request for the catalogue file and the add-on's download | Do not open the Add-ons page |
| **Weather in the Dock** from Open-Meteo (`api.open-meteo.com`, `geocoding-api.open-meteo.com`) | Only when the experimental Dock is on AND you typed a city, or turned on "Use my location" (both off by default); every 30 minutes | The city you typed, or your position rounded to about a kilometre | Leave the city empty and "Use my location" off |
| **Web search** in HyperSearch | Only when you pick "Search the web" | Your search text, to the search engine you chose, in your browser | Do not pick a web result |
| **Ferry** (files to your other computers) | Only when you turn Ferry on (off by default) | Device discovery and the files you send, on your local network only, directly between your devices | Leave Ferry off |
| **Links** (GitHub, the website, Discord, donations) | Only when you click them | Your browser opens the page | Do not click them |

Network folders, FTP servers and phones you open are reached because you opened them, with the credentials you gave Windows or the app.

## Third parties

When one of the connections above is used, that service's own privacy policy applies:
[GitHub](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement),
[Open-Meteo](https://open-meteo.com/en/terms#privacy), and the search engine you chose in Settings.

## Uninstalling

Rusty Explorer is removed with Windows Settings › Apps › Installed apps › Rusty Explorer › Uninstall (or `scoop uninstall rusty-explorer` for the
Scoop copy). Your settings stay in `%APPDATA%\rusty-explorer` until you delete that folder. Anything Rusty Explorer changed in
Windows on your request (default file manager, Open / Save dialogs, the Dock) is given back when you turn it off in Settings.

Questions: open an issue at https://github.com/Vatthanachai/rusty-explorer/issues.
