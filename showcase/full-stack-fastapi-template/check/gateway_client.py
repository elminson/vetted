"""pytest plugin: runs the template's tests against a live server instead of in-process.

`TestClient(app)` becomes an httpx client for GATEWAY_URL, so every request the tests make
goes over HTTP to whatever listens there (FastAPI alone, or fastapi2vetted serve).
"""
import os

import fastapi.testclient
import httpx


class GatewayClient(httpx.Client):
    def __init__(self, app=None, **kwargs):
        super().__init__(base_url=os.environ["GATEWAY_URL"], timeout=30)


fastapi.testclient.TestClient = GatewayClient
