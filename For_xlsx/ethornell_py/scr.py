"""Merge adjacent BGI V0 messages using their original dialogue IDs."""

from bisect import bisect_right
from collections import defaultdict
from pathlib import Path
import re
import struct

from .disassembler import EthornellV0Disassembler, ScriptString, ScriptStringType, V1_MAGIC
from .page_breaks import CLEAR_TEXT, MESSAGE


ENTRY = re.compile(r"([\w/-]+):([0-9]+)-([0-9]+)", re.ASCII)


def read_scr(path: Path) -> dict[str, list[tuple[int, int]]]:
    groups = defaultdict(list)
    for number, line in enumerate(path.read_text(encoding="utf-8-sig").splitlines(), 1):
        entry = line.partition("#")[0].strip()
        if not entry:
            continue
        match = ENTRY.fullmatch(entry)
        if not match:
            raise ValueError(f"{path}:{number}: expected scenario:first-last")
        scene, first, last = match.groups()
        first, last = int(first), int(last)
        if scene.startswith("/") or "//" in scene or scene.endswith("/") or not 1 <= first < last:
            raise ValueError(f"{path}:{number}: invalid range {entry}")
        groups[scene].append((first, last))
    for scene, ranges in groups.items():
        ranges.sort()
        if any(last >= next_first for (_, last), (next_first, _) in zip(ranges, ranges[1:])):
            raise ValueError(f"{path}: overlapping ranges in {scene}")
    return dict(groups)


def merge_messages(data: bytes, strings: list[ScriptString], groups: list[tuple[int, int]]):
    if data.startswith(V1_MAGIC):
        raise ValueError("SCR is supported for BGI V0 scenarios")
    vm = EthornellV0Disassembler(data)
    code_end = vm.disassemble()
    offsets = [offset for offset, _ in vm.instructions]
    indexes = {offset: index for index, offset in enumerate(offsets)}
    messages = [offset for offset, op in vm.instructions if op == MESSAGE]
    text_rows = [index for index, item in enumerate(strings) if item.type == ScriptStringType.Message]
    if len(messages) != len(text_rows):
        raise ValueError("SCR dialogue IDs do not match script messages")

    # H2O's V0 menu position operand also points into the code.
    references = vm.code_addresses + [
        (offset + 2, struct.unpack_from("<I", data, offset + 2)[0])
        for offset, opcode in vm.instructions if opcode == 0xAE
    ]
    targets = {target for _, target in references}
    removed_offsets = []
    removed_rows = set()
    merged_ids = []
    voiced = set()
    pending_voice = False
    for offset, opcode in vm.instructions:
        if opcode in (0x84, 0x85):
            pending_voice = True
        elif opcode in (CLEAR_TEXT, 0xC0, 0xC1, 0xC2):
            pending_voice = False
        elif opcode == MESSAGE:
            if pending_voice:
                voiced.add(offset)
            if struct.unpack_from("<I", data, offset + 6)[0]:
                pending_voice = False

    updated = list(strings)
    for first, last in groups:
        if last > len(messages):
            raise ValueError(f"SCR range {first}-{last} exceeds the dialogue table")
        sequence = messages[first - 1:last]
        label = f"SCR range {first:04}-{last:04}"
        if voiced.intersection(sequence):
            raise ValueError(f"{label} has voiced dialogue")
        for offset in sequence:
            if struct.unpack_from("<II", data, offset + 2) != (0, 1):
                raise ValueError(f"{label} contains a message without a click")
        for left, right in zip(sequence, sequence[1:]):
            gap = vm.instructions[indexes[left] + 1:indexes[right]]
            if any(op != 0xFE for _, op in gap):
                raise ValueError(f"{label} crosses a command between messages")
        if any(sequence[0] + 14 <= target < sequence[-1] + 14 for target in targets):
            raise ValueError(f"{label} has a jump into the merged dialogue")

        rows = text_rows[first - 1:last]
        parts = [strings[row].text.strip() for row in rows]
        if not all(parts):
            raise ValueError(f"{label} contains empty text")
        parts[0] = strings[rows[0]].text.rstrip()
        updated[rows[0]] = ScriptString(" ".join(parts), ScriptStringType.Message)
        merged_ids.append(first - len(removed_offsets))
        removed_rows.update(rows[1:])
        removed_offsets.extend(sequence[1:])

    # A standard V0 message is 14 bytes. Relocate operands before deleting it.
    deleted = set(removed_offsets)
    ends = [offset + 14 for offset in removed_offsets]
    patched = bytearray(data)
    for operand, target in references:
        if target not in indexes and target != code_end:
            raise ValueError(f"Invalid SCR jump target {target:#x}")
        struct.pack_into("<I", patched, operand, target - 14 * bisect_right(ends, target))
    for reference in vm.string_addresses:
        if reference.operand_offset - 10 not in deleted:
            struct.pack_into("<I", patched, reference.operand_offset,
                             reference.text_offset - 14 * len(ends))
    for offset in reversed(removed_offsets):
        del patched[offset:offset + 14]
    return bytes(patched), [item for row, item in enumerate(updated) if row not in removed_rows], merged_ids


def validate_scr_size(data: bytes, merged_ids: list[int]) -> None:
    if not merged_ids:
        return
    vm = EthornellV0Disassembler(data)
    vm.disassemble()
    messages = [item for item in vm.string_addresses if item.type == ScriptStringType.Message]
    for number in merged_ids:
        start = messages[number - 1].text_offset
        if data.index(0, start) - start > 255:
            raise ValueError(f"SCR message {number} exceeds 255 encoded bytes after wrapping")
