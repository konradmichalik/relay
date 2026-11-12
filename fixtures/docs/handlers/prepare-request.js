request.variables.set("requestToken", "file-" + crypto.md5().updateWithText(request.method).digest().toHex().slice(0, 8));
