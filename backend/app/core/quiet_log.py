import logging
import os
import re

_TICKET = re.compile(r"(ticket=)[^&\s]*")


class _NoTickets(logging.Filter):
    def filter(self, record: logging.LogRecord) -> bool:
        args = record.args
        if isinstance(args, tuple) and len(args) >= 3 and isinstance(args[2], str) and "ticket=" in args[2]:
            record.args = (*args[:2], _TICKET.sub(r"\1hidden", args[2]), *args[3:])
        return True


class _FailuresOnly(logging.Filter):
    def filter(self, record: logging.LogRecord) -> bool:
        args = record.args
        if isinstance(args, tuple) and len(args) >= 5 and isinstance(args[4], int):
            return args[4] >= 400
        return True


def install() -> None:
    access = logging.getLogger("uvicorn.access")
    if not any(isinstance(f, _NoTickets) for f in access.filters):
        access.addFilter(_NoTickets())
    if os.environ.get("FFB_ACCESS_LOG") == "1":
        return
    if not any(isinstance(f, _FailuresOnly) for f in access.filters):
        access.addFilter(_FailuresOnly())
