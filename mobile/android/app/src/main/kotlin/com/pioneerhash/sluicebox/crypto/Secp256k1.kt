package com.pioneerhash.sluicebox.crypto

import java.math.BigInteger

/**
 * Minimal pure-Kotlin secp256k1 elliptic curve operations.
 * Only implements what's needed: scalar multiplication of the generator point
 * to derive a compressed public key from a 32-byte private key.
 *
 * secp256k1 parameters:
 *   p = FFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFEFFFFFC2F
 *   a = 0
 *   b = 7
 *   G = (79BE667EF9DCBBAC55A06295CE870B07029BFCDB2DCE28D959F2815B16F81798,
 *        483ADA7726A3C4655DA4FBFC0E1108A8FD17B448A68554199C47D08FFB10D4B8)
 *   n = FFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFEBAAEDCE6AF48A03BBFD25E8CD0364141
 */
object Secp256k1 {

    private val P = BigInteger("FFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFEFFFFFC2F", 16)
    private val N = BigInteger("FFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFEBAAEDCE6AF48A03BBFD25E8CD0364141", 16)
    private val GX = BigInteger("79BE667EF9DCBBAC55A06295CE870B07029BFCDB2DCE28D959F2815B16F81798", 16)
    private val GY = BigInteger("483ADA7726A3C4655DA4FBFC0E1108A8FD17B448A68554199C47D08FFB10D4B8", 16)

    private val ZERO = BigInteger.ZERO
    private val ONE = BigInteger.ONE
    private val TWO = BigInteger.valueOf(2)
    private val THREE = BigInteger.valueOf(3)

    /**
     * A point on the secp256k1 curve. null represents the point at infinity.
     */
    private data class Point(val x: BigInteger, val y: BigInteger)

    /**
     * Derive a 33-byte compressed public key from a 32-byte private key.
     *
     * @param privateKey 32-byte private key (big-endian unsigned integer)
     * @return 33-byte compressed public key (02/03 prefix + 32-byte x-coordinate)
     * @throws IllegalArgumentException if the private key is zero or >= curve order
     */
    fun derivePublicKey(privateKey: ByteArray): ByteArray {
        require(privateKey.size == 32) { "Private key must be 32 bytes" }

        val scalar = BigInteger(1, privateKey)
        require(scalar > ZERO && scalar < N) { "Private key out of valid range" }

        val pubPoint = scalarMultiply(Point(GX, GY), scalar)
            ?: throw IllegalStateException("Scalar multiplication resulted in point at infinity")

        return compressPoint(pubPoint)
    }

    /**
     * Compress a curve point to 33 bytes: prefix (02 if y is even, 03 if odd) + x.
     */
    private fun compressPoint(point: Point): ByteArray {
        val result = ByteArray(33)
        result[0] = if (point.y.testBit(0)) 0x03 else 0x02

        val xBytes = point.x.toByteArray()
        // BigInteger may include a leading zero byte for sign; strip it
        val xStart = if (xBytes.size == 33 && xBytes[0] == 0.toByte()) 1 else 0
        val xLen = xBytes.size - xStart
        // Copy right-aligned into result[1..32]
        val destOffset = 33 - xLen
        System.arraycopy(xBytes, xStart, result, destOffset, xLen)

        return result
    }

    /**
     * Double-and-add scalar multiplication: result = k * P
     */
    private fun scalarMultiply(p: Point, k: BigInteger): Point? {
        var result: Point? = null
        var addend: Point? = p
        var scalar = k

        while (scalar > ZERO) {
            if (scalar.testBit(0)) {
                result = pointAdd(result, addend)
            }
            addend = pointDouble(addend)
            scalar = scalar.shiftRight(1)
        }

        return result
    }

    /**
     * Point addition on secp256k1: R = P + Q
     */
    private fun pointAdd(p: Point?, q: Point?): Point? {
        if (p == null) return q
        if (q == null) return p

        if (p.x == q.x) {
            return if (p.y == q.y) {
                pointDouble(p)
            } else {
                // P + (-P) = infinity
                null
            }
        }

        // lambda = (y2 - y1) / (x2 - x1) mod p
        val dy = (q.y - p.y).mod(P)
        val dx = (q.x - p.x).mod(P)
        val lambda = dy.multiply(dx.modInverse(P)).mod(P)

        // x3 = lambda^2 - x1 - x2 mod p
        val x3 = (lambda.multiply(lambda) - p.x - q.x).mod(P)
        // y3 = lambda * (x1 - x3) - y1 mod p
        val y3 = (lambda.multiply(p.x - x3) - p.y).mod(P)

        return Point(x3, y3)
    }

    /**
     * Point doubling on secp256k1: R = 2P
     * Since a=0 for secp256k1, lambda = 3*x^2 / (2*y)
     */
    private fun pointDouble(p: Point?): Point? {
        if (p == null) return null
        if (p.y == ZERO) return null

        // lambda = 3 * x^2 / (2 * y) mod p  (a=0 for secp256k1)
        val numerator = (THREE.multiply(p.x).multiply(p.x)).mod(P)
        val denominator = (TWO.multiply(p.y)).mod(P)
        val lambda = numerator.multiply(denominator.modInverse(P)).mod(P)

        // x3 = lambda^2 - 2*x mod p
        val x3 = (lambda.multiply(lambda) - TWO.multiply(p.x)).mod(P)
        // y3 = lambda * (x - x3) - y mod p
        val y3 = (lambda.multiply(p.x - x3) - p.y).mod(P)

        return Point(x3, y3)
    }
}
