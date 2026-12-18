"""Read the Markdown table format exported by TL XLSX2MD Converter."""

import re
from pathlib import Path
from typing import Callable, List

from .disassembler import ScriptString, ScriptStringType
from .excel_io import EMPTY_TEXT_MARKER, join_names, split_names

MARKDOWN_LINE_BREAK = re.compile(r"<br\s*/?>", re.IGNORECASE)


def decode_translation_breaks(text: str) -> str:
    """Turn line breaks in edited Markdown cells into actual line endings."""
    return MARKDOWN_LINE_BREAK.sub("\n", text)


def decode_cell(cell: str) -> str:
    # Markdown adds ASCII padding around cells. A full-width space is text.
    cell = cell.strip(" \t").replace(r"\|", "|").replace(r"\n", "\n")
    for marker, whitespace in (("&#32;", " "), ("&#9;", "\t")):
        if cell.startswith(marker):
            cell = whitespace + cell[len(marker):]
        if cell.endswith(marker):
            cell = cell[:-len(marker)] + whitespace
    return cell


def read_markdown_strings(
    path: Path, originals: List[ScriptString], convert_text: Callable[[str], str]
) -> List[ScriptString]:
    rows = []
    for line_number, line in enumerate(path.read_text(encoding="utf-8-sig").split("\n"), 1):
        line = line.strip(" \t")
        if line.startswith("|"):
            cells = re.split(r"(?<!\\)\|", line.removeprefix("|").removesuffix("|"))
            rows.append((line_number, [decode_cell(cell) for cell in cells]))

    if len(rows) < 2 or rows[0][1][:3] != ["", "Original", ""]:
        raise ValueError(f"{path}: expected the XLSX2MD header with the Original column")
    header = rows[0][1]
    separator_line, separator = rows[1]
    if len(separator) != len(header) or not all(re.fullmatch(r":?-{2,}:?", cell) for cell in separator):
        raise ValueError(f"{path}:{separator_line}: malformed Markdown table separator")
    translation_columns = [header.index(name) for name in ("TLE", "Edit", "TLC", "TL") if name in header]
    if not translation_columns:
        raise ValueError(f"{path}: no TLE, Edit, TLC or TL column")

    source_rows = []
    original_names = []
    for item in originals:
        if item.type == ScriptStringType.CharacterName:
            original_names.append(item.text)
        else:
            source_rows.append((original_names, item.text))
            original_names = []

    if original_names or len(rows) - 2 != len(source_rows):
        raise ValueError(f"{path}: expected {len(source_rows)} dialogue rows, found {len(rows) - 2}")

    strings = []
    for (line_number, cells), (names, original_text) in zip(rows[2:], source_rows):
        if len(cells) != len(header):
            raise ValueError(f"{path}:{line_number}: expected {len(header)} columns, found {len(cells)}")
        expected_name = join_names(names)
        if cells[0] != expected_name:
            raise ValueError(f"{path}:{line_number}: original name differs: script {expected_name!r}, MD {cells[0]!r}")
        expected_text = original_text.replace("\r\n", "\n").replace("\r", "\n")
        actual_text = "" if cells[1] == EMPTY_TEXT_MARKER else cells[1]
        if actual_text != expected_text:
            raise ValueError(f"{path}:{line_number}: Original differs: script {expected_text!r}, MD {actual_text!r}")

        translated_names = split_names(cells[2]) if cells[2] else names
        if len(translated_names) != len(names):
            raise ValueError(f"{path}:{line_number}: expected {len(names)} character names, found {len(translated_names)}")
        strings.extend(ScriptString(name, ScriptStringType.CharacterName) for name in translated_names)

        text = original_text
        for index in translation_columns:
            translation = cells[index]
            if translation and (translation != "." or header[index] == "TL"):
                text = (
                    "" if translation == EMPTY_TEXT_MARKER
                    else convert_text(decode_translation_breaks(translation)).replace("\n", "\r\n")
                )
                break
        strings.append(ScriptString(text, ScriptStringType.Message))
    return strings
