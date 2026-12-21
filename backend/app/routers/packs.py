from fastapi import APIRouter, Depends, HTTPException

from app.core.window_guard import require_window
from app.services import packs

router = APIRouter(tags=["packs"])


@router.get("/packs")
def listing() -> dict:
    return packs.status()


@router.post("/packs/{name}/download", dependencies=[Depends(require_window)])
def download(name: str) -> dict:
    try:
        return packs.start(name)
    except ValueError as exc:
        raise HTTPException(status_code=400, detail=str(exc)) from exc


@router.delete("/packs/{name}", dependencies=[Depends(require_window)])
def remove(name: str) -> dict:
    try:
        return packs.remove(name)
    except ValueError as exc:
        raise HTTPException(status_code=400, detail=str(exc)) from exc
