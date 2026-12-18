"""Insert BGI V0 text-window clears before selected message commands."""

from bisect import bisect_left, bisect_right
from collections import defaultdict
from pathlib import Path, PurePosixPath
import struct

from .disassembler import EthornellV0Disassembler, ScriptStringType, V1_MAGIC


CLEAR_TEXT = 0x0011
MESSAGE = 0x0010
# The source line marker, speaker assignment and voice must run after the clear.
MESSAGE_SETUP = {0x00FE, 0x0014, 0x0084, 0x0085}


def read_page_breaks(path: Path) -> dict[str, set[int]]:
    pages = defaultdict(set)
    for line_number, line in enumerate(path.read_text(encoding="utf-8-sig").splitlines(), 1):
        entry = line.partition("#")[0].strip()
        if not entry:
            continue
        scene, separator, number = entry.rpartition(":")
        key = PurePosixPath(scene)
        if (not separator or not scene or key.is_absolute() or "\\" in scene
                or ".." in key.parts or key.as_posix() != scene
                or not number.isascii() or not number.isdecimal() or int(number) < 1):
            raise ValueError(f"{path}:{line_number}: expected a relative scenario name and a one-based message ID")
        message = int(number)
        if message in pages[scene]:
            raise ValueError(f"{path}:{line_number}: duplicate page break {entry}")
        pages[scene].add(message)
    return dict(pages)


def insert_page_breaks(data: bytes, message_ids: set[int]) -> bytes:
    if not message_ids:
        return data
    if data.startswith(V1_MAGIC):
        raise ValueError("Page breaks are supported for BGI V0 scenarios")

    vm = EthornellV0Disassembler(data)
    code_end = vm.disassemble()
    messages = [item for item in vm.string_addresses if item.type == ScriptStringType.Message]
    indexes = {offset: index for index, (offset, _) in enumerate(vm.instructions)}
    sites = []
    for message_id in sorted(message_ids):
        if not 1 <= message_id <= len(messages):
            raise ValueError(f"Message {message_id} is outside the scenario ({len(messages)} messages)")
        message_offset = messages[message_id - 1].operand_offset - 10
        index = indexes.get(message_offset)
        if index is None or vm.instructions[index][1] != MESSAGE:
            raise ValueError(f"Message {message_id} is not a standard BGI message command")
        while index and vm.instructions[index - 1][1] in MESSAGE_SETUP:
            index -= 1
        if index and vm.instructions[index - 1][1] == CLEAR_TEXT:
            continue
        if message_id > 1:
            previous_offset = messages[message_id - 2].operand_offset - 10
            opcode, _, end_message = struct.unpack_from("<Hii", data, previous_offset)
            if opcode == MESSAGE and not end_message:
                raise ValueError(f"Message {message_id} continues the previous message")
        site = vm.instructions[index][0]
        if any(site < target <= message_offset for _, target in vm.code_addresses):
            raise ValueError(f"A jump enters the setup of message {message_id} after the proposed clear")
        sites.append(site)

    if not sites:
        return data

    sites.sort()
    patched = bytearray()
    previous = 0
    for site in sites:
        patched.extend(data[previous:site])
        patched.extend(struct.pack("<H", CLEAR_TEXT))
        previous = site
    patched.extend(data[previous:])

    for operand, target in vm.code_addresses:
        if target not in indexes:
            raise ValueError(f"Invalid code target {target:#x}")
        # Jumps to an insertion point must execute the new clear.
        struct.pack_into("<i", patched, operand + 2 * bisect_right(sites, operand),
                         target + 2 * bisect_left(sites, target))
    for item in vm.string_addresses:
        if not code_end <= item.text_offset < len(data):
            raise ValueError(f"Invalid string target {item.text_offset:#x}")
        struct.pack_into("<i", patched, item.operand_offset + 2 * bisect_right(sites, item.operand_offset),
                         item.text_offset + 2 * bisect_right(sites, item.text_offset))
    return bytes(patched)
