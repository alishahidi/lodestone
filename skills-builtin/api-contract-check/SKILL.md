---
name: api-contract-check
description: Use it when an HTTP or RPC API is added or changed. It compares the contract with the code and finds what breaks callers.
tags: [api]
---

# Compare the contract with the code

1. Find the contract: an OpenAPI or GraphQL file, a `.proto`, or typed clients. When there is none, the code and its tests are the
   contract: say so.
2. For each endpoint that the change touches, read the route, the request and response types, and the validation. Compare with the
   contract:
   - method, path, and names and types of parameters
   - which fields are required, may be missing, or may be null
   - status codes and the form of errors
   - who may call it
3. Sort what changed:
   - **Breaks callers:** a field that is gone, renamed or has another type; a new required input; a stricter check; another status code;
     another default or order.
   - **Safe:** a new optional input, a new field in a response, a new endpoint.
4. Look for callers in this repository. Change them in the same task when they are inside its paths. Otherwise name them.
5. Change the contract and the code together. A test sends a real request and checks the whole response, also for one error.

When the task needs a change that breaks callers, keep the old form working next to the new one if you can. If you cannot, say
in the summary what breaks and for whom.
