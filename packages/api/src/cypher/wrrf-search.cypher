/**
 * Weighted Reciprocal Rank Fusion (WRRF) search query for statements. Adapted
 * from: <https://neo4j.com/developer/genai-ecosystem/hybrid-search/#_full_text_and_vector_search>.
 *
 * Parameters:
 * - query         - full-text search query string
 * - queryVector   - vector representation of the query
 * - finalK        - number of merged results to return
 * - sourceK       - number of results to consider from each source
 *
 * Constants:
 * - rrfConstant   - dampens the impact of rank across sources (30)
 * - sourceWeights - weights the contribution of one source relative to others ({ fulltext: 1.0, vector: 1.0 })
 */

CYPHER 25
LET
    query = $query,
    queryVector = $queryVector,
    finalK = $finalK,
    rrfConstant = 30,
    sourceWeights = {
        `fulltext`: 1.0,
        `vector`: 1.0
    }

CALL (query, queryVector, rrfConstant, sourceWeights) {
    MATCH (statement)
        SEARCH statement IN (
            FULLTEXT INDEX statementSearchText
            FOR query
            LIMIT $sourceK
        ) SCORE AS score
    ORDER BY score DESC, statement.uid ASC
    WITH collect(statement) AS statements, rrfConstant, sourceWeights
    LET weight = coalesce(sourceWeights['fulltext'], 1.0)
    UNWIND CASE WHEN size(statements) = 0 THEN [] ELSE range(0, size(statements) - 1) END AS rankIndex
    RETURN
        statements[rankIndex] AS statement,
        weight / (rrfConstant + rankIndex + 1) AS contribution

    UNION ALL

    MATCH (statement)
        SEARCH statement IN (
            VECTOR INDEX statementEmbedding
            FOR queryVector
            LIMIT $sourceK
        ) SCORE AS score
    ORDER BY score DESC, statement.uid ASC
    WITH collect(statement) AS statements, rrfConstant, sourceWeights
    LET weight = coalesce(sourceWeights['vector'], 1.0)
    UNWIND CASE WHEN size(statements) = 0 THEN [] ELSE range(0, size(statements) - 1) END AS rankIndex
    RETURN
        statements[rankIndex] AS statement,
        weight / (rrfConstant + rankIndex + 1) AS contribution
}
WITH statement, finalK, sum(contribution) AS wrrf
ORDER BY wrrf DESC, statement.uid ASC
WITH collect({statement: statement, wrrf: wrrf}) AS orderedRows, finalK
LET limitedRows = orderedRows[..finalK]
UNWIND limitedRows AS row
WITH row.statement AS statement, row.wrrf AS wrrf
MATCH (narrator:Person)<-[:INTERVIEWS]-(interview:Interview)-[:HAS_TRANSCRIPT]->(transcript:Transcript)-[span:CONTAINS]->(statement)

RETURN interview, transcript, statement, span, wrrf, narrator
