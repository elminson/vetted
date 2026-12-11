"""A FastAPI app that uses every feature fastapi2vetted converts, plus a few it reports."""
from datetime import datetime
from enum import Enum
from typing import Annotated, Literal

from fastapi import APIRouter, Body, Cookie, Depends, FastAPI, Header, HTTPException, Query, WebSocket, status
from pydantic import BaseModel, Field

app = FastAPI(title="Sample", version="2.1.0")


class Status(str, Enum):
    ACTIVE = "active"
    ON_HOLD = "on-hold"


class Tag(BaseModel):
    label: str = Field(min_length=1, pattern=r"^[a-z\-]+$")


class Order(BaseModel):
    """An order placed by a customer."""

    type: Literal["retail", "wholesale"]
    status: Status = Status.ACTIVE
    quantity: int = Field(default=1, ge=1, le=1000)
    discount: float | None = Field(default=None, gt=0, lt=1)
    tags: list[Tag] = []
    note: str = "none"
    rush: bool = False
    customer_id: str = Field(alias="customerId", description="The customer's id")
    placed_at: datetime | None = None


class Receipt(BaseModel):
    id: int
    order: Order


async def api_key(x_api_key: Annotated[str, Header()], x_trace: Annotated[str | None, Header()] = None) -> str:
    if x_api_key != "k":
        raise HTTPException(status_code=status.HTTP_403_FORBIDDEN, detail="Forbidden")
    return x_api_key


@app.post("/orders", status_code=201)
async def create_order(order: Order, key: Annotated[str, Depends(api_key)]) -> Receipt:
    return Receipt(id=1, order=order)


@app.get("/shops/{shop_id}/orders/{order_id}")
async def read_order(shop_id: int, order_id: str, verbose: bool = False,
                     page_size: Annotated[int, Query(alias="page-size", gt=0)] = 20) -> Receipt:
    raise HTTPException(404, detail="Order not found")


@app.put("/orders/{order_id}", responses={409: {"description": "Version conflict"}})
async def replace_order(order_id: int, order: Order, reason: Annotated[str, Body(max_length=200)]) -> Receipt:
    return Receipt(id=order_id, order=order)


@app.delete("/orders/{order_id}")
async def delete_order(order_id: int, x_request_id: Annotated[str, Header()], session: Annotated[str | None, Cookie()] = None):
    return None


@app.websocket("/live")
async def live(ws: WebSocket):
    await ws.accept()


class Pagination:
    def __init__(self, page: int = 1):
        self.page = page


reports = APIRouter(prefix="/reports", tags=["reports"])


@reports.get("/{report_id}")
async def read_report(report_id: int, paging: Annotated[Pagination, Depends()]) -> dict[str, int]:
    return {"report_id": report_id, "page": paging.page}


app.include_router(reports, prefix="/api/v2")
