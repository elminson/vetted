"""Reference app: the three endpoints every port must match."""
from typing import Annotated
from fastapi import Depends, FastAPI, Header, HTTPException
from pydantic import BaseModel, Field

app = FastAPI(title="bench")


class Item(BaseModel):
    name: str = Field(min_length=1, max_length=50)
    price: float = Field(gt=0, le=1e15)
    tax: float | None = Field(default=None, ge=0, le=1e15)


class ItemOut(BaseModel):
    name: str
    price: float
    tax: float | None = None
    price_with_tax: float


class ReadItem(BaseModel):
    item_id: int
    q: str | None = None


class Page(BaseModel):
    user: str
    skip: int
    limit: int


async def common(skip: int = 0, limit: Annotated[int, Field(le=100)] = 10) -> dict:
    return {"skip": skip, "limit": limit}


async def current_user(x_token: Annotated[str, Header()]) -> str:
    if x_token != "secret":
        raise HTTPException(status_code=401, detail="bad token")
    return "alice"


@app.get("/items/{item_id}")
async def read_item(item_id: int, q: str | None = None) -> ReadItem:
    return ReadItem(item_id=item_id, q=q)


@app.post("/items")
async def create_item(item: Item) -> ItemOut:
    return ItemOut(**item.model_dump(), price_with_tax=item.price + (item.tax or 0))


@app.get("/users/me/items")
async def my_items(user: Annotated[str, Depends(current_user)], page: Annotated[dict, Depends(common)]) -> Page:
    return Page(user=user, **page)
