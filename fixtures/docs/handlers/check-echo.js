client.test("Handler file sees the response", function () {
    client.assert(response.body.query.source[0] === "file", "source should be file");
});
