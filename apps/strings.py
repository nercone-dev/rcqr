#!/usr/bin/env python3
"""Writes the texts of both applications from apps/strings.json, their only source.

    python3 apps/strings.py          write the files
    python3 apps/strings.py --check  fail if they differ, or a text is not used
"""

import json
import re
import sys
from pathlib import Path
from typing import Any, Dict, List, Tuple
from xml.sax.saxutils import escape

class Strings:
    ROOT: Path = Path(__file__).resolve().parent
    IOS: Path = ROOT / "ios" / "RCQR"
    ANDROID: Path = ROOT / "android" / "app" / "src" / "main"
    LANGUAGES: Tuple[str, ...] = ("en", "ja")
    # Texts of iOS that the system shows, and that no code uses.
    PERMISSIONS: str = "permissions"
    HEADER: str = "Written by apps/strings.py from apps/strings.json. Do not edit."

    def __init__(self) -> None:
        self.groups: Dict[str, List[Dict[str, Any]]] = json.loads((self.ROOT / "strings.json").read_text(encoding="utf-8"))
        ids = [text["id"] for texts in self.groups.values() for text in texts]
        if len(set(ids)) != len(ids):
            raise SystemExit("an id is there twice")
        for text in self.texts("ios") + self.texts("android"):
            shown = [sorted(re.findall(r"%\d\$[sd]", form)) for language in self.LANGUAGES for form in self.forms(text[language]).values()]
            if any(arguments != shown[0] for arguments in shown):
                raise SystemExit(f"{text['id']} has other arguments in another language")

    def texts(self, platform: str) -> List[Dict[str, Any]]:
        return [text for group, texts in self.groups.items() if group != self.PERMISSIONS
                for text in texts if text.get("only", platform) == platform]

    @staticmethod
    def forms(text: Any) -> Dict[str, str]:
        return text if isinstance(text, dict) else {"other": text}

    # Android

    @staticmethod
    def android_text(text: str) -> str:
        text = escape(text).replace("\\", "\\\\").replace("'", "\\'").replace('"', '\\"')
        return "\\" + text if text[:1] in ("@", "?") else text

    def android(self, language: str) -> str:
        lines = ['<?xml version="1.0" encoding="utf-8"?>', f"<!-- {self.HEADER} -->", "<resources>"]
        if language == "en":
            lines.append('    <string name="app_name" translatable="false">RCQR</string>')
        for text in self.texts("android"):
            if isinstance(text[language], dict):
                lines.append(f'    <plurals name="{text["id"]}">')
                lines += [f'        <item quantity="{quantity}">{self.android_text(form)}</item>' for quantity, form in text[language].items()]
                lines.append("    </plurals>")
            else:
                lines.append(f'    <string name="{text["id"]}">{self.android_text(text[language])}</string>')
        return "\n".join([*lines, "</resources>", ""])

    # iOS, where the English text is the key

    @staticmethod
    def ios_text(text: str, positions: bool = True) -> str:
        """A single argument needs no position."""
        convert = {"s": "@", "d": "lld"}
        many = positions and len(re.findall(r"%\d\$[sd]", text)) > 1
        return re.sub(r"%(\d)\$([sd])", lambda m: f"%{m[1] + '$' if many else ''}{convert[m[2]]}", text)

    @classmethod
    def ios_key(cls, text: Dict[str, Any]) -> str:
        return cls.ios_text(cls.forms(text["en"])["other"], positions=False)

    @classmethod
    def ios_entry(cls, text: Dict[str, Any], languages: Tuple[str, ...]) -> Dict[str, Any]:
        def unit(form: str) -> Dict[str, Any]:
            return {"stringUnit": {"state": "translated", "value": cls.ios_text(form)}}

        entry: Dict[str, Any] = {}
        for language in languages:
            value = text[language]
            if isinstance(value, dict):
                entry[language] = {"variations": {"plural": {quantity: unit(form) for quantity, form in value.items()}}}
            else:
                entry[language] = unit(value)
        return {"comment": text["id"], "extractionState": "manual", "localizations": entry}

    def ios(self) -> str:
        entries: Dict[str, Any] = {}
        for text in self.texts("ios"):
            key = self.ios_key(text)
            entry = self.ios_entry(text, self.LANGUAGES)
            if key in entries and entries[key]["localizations"] != entry["localizations"]:
                raise SystemExit(f"“{key}” has two translations")
            entries[key] = entry
        return self.catalog(entries)

    def ios_info(self) -> str:
        entries = {text["id"]: self.ios_entry(text, self.LANGUAGES) for text in self.groups[self.PERMISSIONS]}
        return self.catalog(entries)

    @staticmethod
    def catalog(entries: Dict[str, Any]) -> str:
        out = {"sourceLanguage": "en", "strings": dict(sorted(entries.items())), "version": "1.0"}
        return json.dumps(out, ensure_ascii=False, indent=2) + "\n"

    # Both

    def files(self) -> Dict[Path, str]:
        return {
            self.IOS / "Localizable.xcstrings": self.ios(),
            self.IOS / "InfoPlist.xcstrings": self.ios_info(),
            self.ANDROID / "res" / "values" / "strings.xml": self.android("en"),
            self.ANDROID / "res" / "values-ja" / "strings.xml": self.android("ja"),
        }

    def unused(self) -> List[str]:
        swift = "\n".join(f.read_text(encoding="utf-8") for f in self.IOS.rglob("*.swift"))
        # An interpolation stands for an argument.
        literals = {re.sub(r"\\\((?:[^()]|\([^()]*\))*\)", "%", literal) for literal in re.findall(r'"((?:[^"\\\n]|\\\((?:[^()\n]|\([^()\n]*\))*\)|\\[^(\n])*)"', swift)}
        kotlin = "\n".join(f.read_text(encoding="utf-8") for f in (self.ANDROID / "kotlin").rglob("*.kt"))
        out = [f"ios: {text['id']}" for text in self.texts("ios") if re.sub(r"%(?:@|lld)", "%", self.ios_key(text)) not in literals]
        return out + [f"android: {text['id']}" for text in self.texts("android") if not re.search(rf"\bR\.(?:string|plurals)\.{text['id']}\b", kotlin)]

    def check(self) -> None:
        problems = [f"{path.relative_to(self.ROOT)} is out of date: run apps/strings.py" for path, content in self.files().items()
                    if not path.exists() or path.read_text(encoding="utf-8") != content]
        problems += [f"not used: {text}" for text in self.unused()]
        if problems:
            raise SystemExit("\n".join(problems))

    def write(self) -> None:
        for path, content in self.files().items():
            path.write_text(content, encoding="utf-8")

if __name__ == "__main__":
    if sys.argv[1:] == ["--check"]:
        Strings().check()
    elif not sys.argv[1:]:
        Strings().write()
    else:
        raise SystemExit(__doc__)
