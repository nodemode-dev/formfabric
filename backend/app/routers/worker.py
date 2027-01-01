from fastapi import APIRouter

from app.core import worker

router = APIRouter()


@router.post("/worker/stop")
async def stop() -> dict:
    worker.stop("it was asked to stop")
    return {"ok": True, "stopping": True}
